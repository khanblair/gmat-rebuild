#include "host.hpp"
#include "check.hpp"
#include "sequence.hpp"

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <regex>
#include <set>
#include <string>
#include <vector>

#include "FileManager.hpp"

namespace {
constexpr std::uintmax_t kGuardMaxBytes = 1024 * 1024;
constexpr std::size_t kGuardMaxFiles = 1000;
constexpr std::size_t kGuardMaxDepth = 32;

struct Guard {
   std::set<std::string> seen;
};

// A path that exists must be a regular file of at most 1 MiB. A missing path
// is left to GMAT, which reports it as a load error.
bool acceptable_source(const std::filesystem::path& path)
{
   std::error_code error;
   const bool exists = std::filesystem::exists(path, error);
   if (error)
      return false;
   if (!exists)
      return true;
   return std::filesystem::is_regular_file(path, error) && !error &&
          std::filesystem::file_size(path, error) <= kGuardMaxBytes && !error;
}

// The files GMAT may open for one #Include name. An absolute name is used as
// given. A relative name is tried in the mission folder and in the include
// folders that GMAT searches, so every file it could read is checked.
std::vector<std::filesystem::path> include_candidates(const std::string& name,
                                                      const std::filesystem::path& from)
{
   const std::filesystem::path given(name);
   if (given.is_absolute())
      return {given};
   std::vector<std::filesystem::path> candidates{from.parent_path() / given};
   try {
      const std::string found = FileManager::Instance()->GetGmatIncludePath(name);
      if (!found.empty())
         candidates.push_back(found);
   } catch (const BaseException&) {
   }
   return candidates;
}

bool guard_file(const std::filesystem::path& file, std::size_t depth, Guard& guard);

// Checks one file, then every file it names with #Include or FunctionPath.
// Returns false when the file or any file below it must be refused.
bool guard_file(const std::filesystem::path& file, std::size_t depth, Guard& guard)
{
   if (!acceptable_source(file))
      return false;
   std::error_code error;
   if (!std::filesystem::is_regular_file(file, error) || error)
      return true;
   const std::string key = std::filesystem::weakly_canonical(file, error).string();
   if (error)
      return false;
   if (guard.seen.count(key) != 0)
      return true;
   if (guard.seen.size() >= kGuardMaxFiles || depth > kGuardMaxDepth)
      return false;
   guard.seen.insert(key);

   static const std::regex include_field(
      "#[Ii]nclude[[:space:]]+['\"]([^'\"]+)['\"]");
   static const std::regex path_field(
      "FunctionPath[[:space:]]*=[[:space:]]*['\"]([^'\"]+)['\"]");
   std::ifstream input(file);
   std::string line;
   while (std::getline(input, line)) {
      std::smatch match;
      if (std::regex_search(line, match, include_field)) {
         for (const auto& candidate : include_candidates(match[1].str(), file))
            if (!guard_file(candidate, depth + 1, guard))
               return false;
      }
      if (std::regex_search(line, match, path_field)) {
         const std::filesystem::path value(match[1].str());
         const auto path = value.is_absolute() ? value : file.parent_path() / value;
         if (!guard_file(path, depth + 1, guard))
            return false;
      }
   }
   return true;
}

bool safe_sources(const std::filesystem::path& mission)
{
   std::error_code error;
   if (!std::filesystem::is_regular_file(mission, error) || error ||
       std::filesystem::file_size(mission, error) > kGuardMaxBytes || error)
      return false;
   Guard guard;
   return guard_file(mission, 0, guard);
}
}

bool EngineHost::check_mission()
{
   send_state("loading");
   try {
      if (!safe_sources(script_path_)) {
         receiver_.ShowMessage("Check refused a non-regular or oversized source file.\n");
         send_load_error();
         send_end("load-error", -1);
         return false;
      }
      if (!moderator_->InterpretScript(script_path_) || receiver_.include_missing()) {
         send_load_error();
         receiver_.finish_loading();
         send_end("load-error", -1);
         return false;
      }
      receiver_.finish_loading();
      channel_.send(FrameType::CheckResult,
                    inspect_mission(moderator_, script_path_, output_directory_,
                                    engine_directory_));
      send_end("completed", 1);
      return true;
   } catch (const BaseException& exception) {
      receiver_.ShowMessage(exception.GetFullMessage() + "\n");
   } catch (const std::exception& exception) {
      receiver_.ShowMessage(std::string("Engine host exception: ") + exception.what() + "\n");
   } catch (...) {
      receiver_.ShowMessage("Engine host caught an unknown exception.\n");
   }
   receiver_.finish_loading();
   send_load_error();
   send_end("load-error", -1);
   return false;
}

// Answers a `sequence` request. The script is loaded the way a pre-run check loads it,
// so no mission step runs. Returns true when the answer ended the session.
// A malformed request, or one after a run started, gets an error part and returns false.
bool EngineHost::answer_sequence(const std::string& payload)
{
   if (run_used_ || run_active_) {
      send_sequence_error(channel_, "The sequence is only read before a run starts.");
      return false;
   }
   if (!is_sequence_request(payload)) {
      send_sequence_error(channel_, "Sequence request is malformed.");
      return false;
   }
   run_used_ = true;
   send_state("loading");
   bool loaded = false;
   try {
      if (!safe_sources(script_path_))
         receiver_.ShowMessage("Check refused a non-regular or oversized source file.\n");
      else
         loaded = moderator_->InterpretScript(script_path_) && !receiver_.include_missing();
   } catch (const BaseException& exception) {
      receiver_.ShowMessage(exception.GetFullMessage() + "\n");
   } catch (const std::exception& exception) {
      receiver_.ShowMessage(std::string("Engine host exception: ") + exception.what() + "\n");
   } catch (...) {
      receiver_.ShowMessage("Engine host caught an unknown exception.\n");
   }
   if (!loaded) {
      send_load_error();
      receiver_.finish_loading();
      channel_.send_end("load-error", -1, 0);
      return true;
   }
   receiver_.finish_loading();
   try {
      if (send_sequence_tree(moderator_, channel_))
         channel_.send_end("completed", 1, 0);
   } catch (const BaseException& exception) {
      send_sequence_error(channel_, exception.GetFullMessage());
   } catch (const std::exception& exception) {
      send_sequence_error(channel_, std::string("Engine host exception: ") + exception.what());
   } catch (...) {
      send_sequence_error(channel_, "Engine host caught an unknown exception.");
   }
   return true;
}
