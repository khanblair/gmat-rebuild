// Command summary: reads the spacecraft state after each mission command from a
// finished run and sends GMAT's own summary text in the chosen coordinate system.
// GMAT buffers the state during the run, so no mission step runs here.

#include <cstddef>
#include <exception>
#include <regex>
#include <string>
#include <vector>

#include "BaseException.hpp"
#include "GmatBase.hpp"
#include "GmatCommand.hpp"
#include "Moderator.hpp"
#include "host.hpp"
#include "protocol.hpp"
#include "summary.hpp"

namespace {

// GMAT object names are letters, digits and underscores. Anything else is refused.
bool valid_object_name(const std::string& name)
{
   static const std::regex name_regex("^[A-Za-z_][A-Za-z0-9_]{0,63}$");
   return std::regex_match(name, name_regex);
}

std::string bool_json(bool value)
{
   return value ? "true" : "false";
}

// Cuts text at the byte limit. Returns true when it was cut.
bool cap_text(std::string& text)
{
   if (text.size() <= kSummaryTextLimit)
      return false;
   text.resize(kSummaryTextLimit);
   return true;
}

void send_command_frame(Channel& channel, std::size_t index, GmatCommand* command,
                        const std::string& coordinate_system, bool& ok)
{
   command->SetupSummary(coordinate_system, false, false);
   // GMAT's "Summary" parameter (GmatCommand::SUMMARY is protected) builds the text from the buffered state.
   std::string text = command->GetStringParameter(std::string("Summary"));
   const bool truncated = cap_text(text);
   ok = channel.send(FrameType::Summary,
                     "{" + json_string("kind", "command") +
                        ",\"index\":" + std::to_string(index) + "," +
                        json_string("type", command->GetTypeName()) + "," +
                        json_string("summary", text) +
                        ",\"summary_truncated\":" + bool_json(truncated) + "}");
}

}  // namespace

namespace {

// Reads the fields of a summary payload. Each key takes one value type:
// coordinate_system a quoted name, command a plain number of up to 9 digits.
bool parse_fields(const std::string& fields, SummaryRequest& request, bool& has_system,
                  std::string& error)
{
   const std::regex field("\\\"([a-z_]+)\\\"\\s*:\\s*(\\\"[A-Za-z0-9_]*\\\"|[0-9]+)");
   bool has_command = false;
   for (auto it = std::sregex_iterator(fields.begin(), fields.end(), field);
        it != std::sregex_iterator(); ++it) {
      const std::string key = (*it)[1].str();
      const std::string value = (*it)[2].str();
      const bool quoted = value[0] == '"';
      if (key == "coordinate_system") {
         if (!quoted || has_system) {
            error = "Summary request has a bad coordinate_system value.";
            return false;
         }
         request.coordinate_system = value.substr(1, value.size() - 2);
         has_system = true;
      } else if (key == "command") {
         if (quoted || has_command) {
            error = "Summary request has a bad command value.";
            return false;
         }
         std::size_t index = 0;
         for (const char digit : value)
            index = index * 10 + static_cast<std::size_t>(digit - '0');
         request.index = index;
         request.has_index = true;
         has_command = true;
      } else {
         error = "Summary request has an unknown field: " + key + ".";
         return false;
      }
   }
   return true;
}

}  // namespace

bool parse_summary_request(const std::string& json, SummaryRequest& request,
                           std::string& error)
{
   try {
      const std::regex whole(
         "^\\s*\\{\\s*\\\"action\\\"\\s*:\\s*\\\"summary\\\"((?:\\s*,\\s*\\\"[a-z_]+\\\"\\s*:\\s*"
         "(?:\\\"[A-Za-z0-9_]*\\\"|[0-9]{1,9}))*)\\s*\\}\\s*$");
      std::smatch match;
      if (!std::regex_match(json, match, whole)) {
         error = "Summary request is malformed.";
         return false;
      }
      bool has_system = false;
      if (!parse_fields(match[1].str(), request, has_system, error))
         return false;
      if (!has_system) {
         error = "Summary request needs a coordinate_system.";
         return false;
      }
   } catch (const std::exception&) {
      error = "Summary request is malformed.";
      return false;
   }
   if (!valid_object_name(request.coordinate_system)) {
      error = "Coordinate system name is not valid.";
      return false;
   }
   return true;
}

void send_summary_error(Channel& channel, const std::string& message)
{
   channel.send(FrameType::Summary, "{" + json_string("kind", "error") + "," +
                                       json_string("message", message) + "}");
}

void send_command_summaries(Moderator* moderator, Channel& channel,
                            const SummaryRequest& request)
{
   std::vector<GmatCommand*> commands;
   try {
      for (GmatCommand* command = moderator->GetFirstCommand(); command != nullptr;
           command = command->GetNext())
         commands.push_back(command);

      GmatBase* system = moderator->GetConfiguredObject(request.coordinate_system);
      if (system == nullptr || !system->IsOfType("CoordinateSystem")) {
         send_summary_error(channel, "Unknown coordinate system: " +
                                        request.coordinate_system + ".");
         return;
      }
      if (request.has_index && request.index >= commands.size()) {
         send_summary_error(channel, "No command at position " +
                                        std::to_string(request.index) +
                                        "; the sequence has " +
                                        std::to_string(commands.size()) + " commands.");
         return;
      }
   } catch (const BaseException& exception) {
      send_summary_error(channel, exception.GetFullMessage());
      return;
   } catch (const std::exception& exception) {
      send_summary_error(channel, std::string("Engine host exception: ") + exception.what());
      return;
   }

   std::size_t first = 0;
   std::size_t stop = commands.size();
   if (request.has_index) {
      first = request.index;
      stop = request.index + 1;
   }
   const bool truncated = !request.has_index && stop > kSummaryCommandLimit;
   if (truncated)
      stop = kSummaryCommandLimit;

   for (std::size_t index = first; index < stop; ++index) {
      bool ok = false;
      try {
         send_command_frame(channel, index, commands[index], request.coordinate_system, ok);
      } catch (const BaseException& exception) {
         send_summary_error(channel, exception.GetFullMessage());
         return;
      } catch (const std::exception& exception) {
         send_summary_error(channel, std::string("Engine host exception: ") + exception.what());
         return;
      }
      if (!ok)
         return;
   }

   if (!channel.send(FrameType::Summary,
                     "{" + json_string("kind", "summary-end") +
                        ",\"commands\":" + std::to_string(commands.size()) +
                        ",\"commands_truncated\":" + bool_json(truncated) + "}"))
      return;
   channel.send_end("completed", 1, 0);
}

// Answers a `summary` control frame. Only a run that ended as completed has
// buffered command data. The host stays in its loop after any error.
void EngineHost::answer_summary(const std::string& payload)
{
   try {
      SummaryRequest request;
      std::string error;
      if (!parse_summary_request(payload, request, error)) {
         send_summary_error(channel_, error);
         return;
      }
      // `end` is queued before run_active_ is cleared, so a run that has ended
      // is still active for a moment. Wait for that thread to finish instead of refusing.
      if (run_active_ && !ended_) {
         send_summary_error(channel_, "A mission run is still active. Ask again after it ends.");
         return;
      }
      if (mission_thread_.joinable())
         mission_thread_.join();
      if (!run_completed_ || moderator_ == nullptr) {
         send_summary_error(channel_, "No finished run to summarize. Run the mission first.");
         return;
      }
      send_command_summaries(moderator_, channel_, request);
   } catch (const std::exception& exception) {
      send_summary_error(channel_, std::string("Engine host exception: ") + exception.what());
   } catch (...) {
      send_summary_error(channel_, "Engine host caught an unknown exception.");
   }
}
