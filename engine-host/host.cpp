#include "host.hpp"

#include <algorithm>
#include <cctype>
#include <filesystem>
#include <fstream>
#include <fcntl.h>
#include <poll.h>
#include <regex>
#include <sstream>
#include <chrono>
#include <sys/stat.h>
#include <unistd.h>

#include "GmatGlobal.hpp"
#include "FileManager.hpp"
#include "MessageInterface.hpp"
#include "Solver.hpp"

namespace {

std::string json_number_list(const std::vector<int>& values)
{
   std::ostringstream result;
   result << '[';
   for (std::size_t index = 0; index < values.size(); ++index) {
      if (index != 0)
         result << ',';
      result << values[index];
   }
   result << ']';
   return result.str();
}

std::string solver_status_name(int status)
{
   switch (status) {
   case Gmat::CONVERGED: return "converged";
   case Gmat::IN_TOLERANCE: return "converged";
   default: return "not-converged";
   }
}

}  // namespace

EngineHost::EngineHost(const std::string& engine_directory,
                       const std::string& script_path,
                       const std::string& output_directory,
                       Channel& channel)
   : engine_directory_(engine_directory),
     script_path_(script_path),
     output_directory_(output_directory),
     channel_(channel),
     receiver_(output_directory_, [this](const std::string& message) {
        channel_.send(FrameType::Log, "{" + json_string("text", message) + "}");
     }),
     moderator_(nullptr),
     stop_requested_(false),
     run_active_(false),
     initialized_(false)
{
}

EngineHost::~EngineHost()
{
   stop();
   MessageInterface::SetMessageReceiver(nullptr);
}

bool EngineHost::write_startup_file(const std::string& path)
{
   std::ifstream input(engine_directory_ + "/bin/gmat_startup_file.txt");
   std::ofstream output(path);
   if (!input || !output)
      return false;
   std::string line;
   while (std::getline(input, line)) {
      const auto equals = line.find('=');
      const std::string key = line.substr(0, equals);
      if (key.find("PLUGIN") == 0 && equals != std::string::npos) {
         const auto start = line.find_first_not_of(" \t", equals + 1);
         if (start != std::string::npos)
            line = "PLUGIN = " + (std::filesystem::path(engine_directory_ + "/bin") /
                   line.substr(start)).lexically_normal().string();
      } else if (key.find("ROOT_PATH") == 0) {
         line = "ROOT_PATH = " + engine_directory_ + "/";
      } else if (key.find("OUTPUT_PATH") == 0) {
         line = "OUTPUT_PATH = " + output_directory_ + "/";
      } else if (key.find("LOG_FILE") == 0) {
         line = "LOG_FILE = OUTPUT_PATH/GmatLog.txt";
      }
      output << line << '\n';
   }
   return output.good();
}

bool EngineHost::initialize()
{
   const std::string startup_file = output_directory_ + "/gmat_startup_file.txt";
   if (!write_startup_file(startup_file))
      return false;
   const std::string stdout_path = output_directory_ + "/engine-stdout.log";
   const int stdout_fd = ::open(stdout_path.c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0600);
   if (stdout_fd < 0 || ::dup2(stdout_fd, STDOUT_FILENO) < 0)
      return false;
   if (stdout_fd != STDOUT_FILENO)
      ::close(stdout_fd);

   const std::string engine_bin = engine_directory_ + "/bin";
   if (::chdir(engine_bin.c_str()) != 0)
      return false;

   MessageInterface::SetMessageReceiver(&receiver_);
   GmatGlobal::Instance()->SetBatchMode(true);
   moderator_ = Moderator::Instance();
   if (moderator_ == nullptr || !moderator_->Initialize(startup_file))
      return false;

   FileManager::Instance()->SetAbsPathname("OUTPUT_PATH", output_directory_ + "/");
   FileManager::Instance()->SetAbsPathname("LOG_FILE", output_directory_ + "/GmatLog.txt");
   moderator_->CreateDefaultParameters();
   initialized_ = true;
   const std::string version = GmatGlobal::Instance()->GetGmatVersion();
   channel_.send(FrameType::Ready, "{" + json_string("version", version) + "}");
   return true;
}

void EngineHost::serve()
{
   try {
      FrameType type;
      std::string payload;
      while (channel_.is_open()) {
         pollfd wait_for_input{channel_.fd(), POLLIN, 0};
         const int available = ::poll(&wait_for_input, 1, 10);
         if (stop_requested_ && run_started_ && !ended_)
            moderator_->ChangeRunState("Stop");
         if (available == 0 || (available < 0 && errno == EINTR))
            continue;
         if (available < 0 || !channel_.receive(type, payload))
            break;
         if (type != FrameType::Command)
            continue;
         const std::string command = command_name(payload);
         if (command == "run" && !run_used_) {
            run_used_ = true;
            run_active_ = true;
            mission_thread_ = std::thread(&EngineHost::run_mission, this);
         } else if (command == "stop") {
            request_stop();
         }
      }
   } catch (const std::exception& exception) {
      receiver_.ShowMessage(std::string("Protocol error: ") + exception.what() + "\n");
   }

   request_stop();
   while (run_active_) {
      if (run_started_)
         moderator_->ChangeRunState("Stop");
      std::this_thread::sleep_for(std::chrono::milliseconds(10));
   }
   if (mission_thread_.joinable())
      mission_thread_.join();
}

void EngineHost::stop()
{
   request_stop();
   while (run_active_) {
      if (run_started_)
         moderator_->ChangeRunState("Stop");
      std::this_thread::sleep_for(std::chrono::milliseconds(10));
   }
   if (mission_thread_.joinable())
      mission_thread_.join();
   if (initialized_ && moderator_ != nullptr) {
      moderator_->Finalize();
      initialized_ = false;
   }
}

void EngineHost::run_mission()
{
   int status = -1;
   send_state("loading");
   try {
      if (!moderator_->InterpretScript(script_path_)) {
         send_load_error();
         receiver_.finish_loading();
         send_end("load-error", status);
         ended_ = true;
         run_active_ = false;
         return;
      }
      receiver_.finish_loading();

      if (stop_requested_) {
         send_end("stopped", status);
         ended_ = true;
         run_active_ = false;
         return;
      }
      send_state("running");
      run_started_ = true;
      status = moderator_->RunMission();
      run_started_ = false;
      send_solver_results();
   } catch (const BaseException& exception) {
      receiver_.ShowMessage(exception.GetFullMessage() + "\n");
      status = -1;
   } catch (const std::exception& exception) {
      receiver_.ShowMessage(std::string("Engine host exception: ") + exception.what() + "\n");
      status = -1;
   } catch (...) {
      receiver_.ShowMessage("Engine host caught an unknown exception.\n");
      status = -1;
   }

   run_started_ = false;
   if (status == -4)
      send_end("stopped", status);
   else
      send_end(status == 1 ? "completed" : "run-error", status);
   ended_ = true;
   run_active_ = false;
}

void EngineHost::send_load_error()
{
   const std::string text = receiver_.messages();
   const std::vector<int> lines = line_numbers(text);
   channel_.send(FrameType::LoadError,
                 "{" + json_string("message", text) +
                    ",\"lines\":" + json_number_list(lines) + "}");
}

void EngineHost::send_solver_results()
{
   const ObjectMap* objects = moderator_->GetConfiguredObjectMap();
   if (objects == nullptr)
      return;

   for (const auto& entry : *objects) {
      auto* solver = dynamic_cast<Solver*>(entry.second);
      if (solver == nullptr)
         continue;

      int status = GmatGlobal::Instance()->GetSolverStatus(entry.first);
      std::string source = "engine-status";
      if (status == Gmat::UNKNOWN_STATUS) {
         const int parameter_id = solver->GetParameterID("IntegerSolverStatus");
         if (parameter_id >= 0)
            status = solver->GetIntegerParameter(parameter_id);
         source = "engine-object";
      }
      // GMAT keeps only the latest status for repeated target blocks.
      if (receiver_.solver_failed()) {
         status = Gmat::FAILED;
         source = "message-history";
      }
      channel_.send(FrameType::SolverResult,
                    "{" + json_string("name", entry.first) +
                       "," + json_string("status", solver_status_name(status)) +
                       "," + json_string("source", source) + "}");
   }
}

void EngineHost::send_state(const std::string& state)
{
   channel_.send(FrameType::RunState, "{" + json_string("state", state) + "}");
}

void EngineHost::send_end(const std::string& status, int engine_status)
{
   channel_.send(FrameType::End,
                 "{" + json_string("status", status) +
                    ",\"engine_status\":" + std::to_string(engine_status) + "}");
}

void EngineHost::request_stop()
{
   stop_requested_ = true;
   if (run_started_ && moderator_ != nullptr)
      moderator_->ChangeRunState("Stop");
}

std::string EngineHost::command_name(const std::string& json)
{
   const std::regex command_regex("^\\s*\\{\\s*\\\"action\\\"\\s*:\\s*\\\"(run|stop)\\\"\\s*\\}\\s*$");
   std::smatch match;
   if (std::regex_match(json, match, command_regex))
      return match[1].str();
   return {};
}

std::vector<int> EngineHost::line_numbers(const std::string& text)
{
   std::vector<int> lines;
   const std::regex line_regex("[Ll]ine[[:space:]]+([0-9]+)");
   for (std::sregex_iterator it(text.begin(), text.end(), line_regex), end;
        it != end; ++it) {
      int line = 0;
      try { line = std::stoi((*it)[1].str()); }
      catch (const std::out_of_range&) { continue; }
      if (std::find(lines.begin(), lines.end(), line) == lines.end())
         lines.push_back(line);
   }
   const std::regex numbered_line_regex("\\\"[[:space:]]*([0-9]+):");
   for (std::sregex_iterator it(text.begin(), text.end(), numbered_line_regex), end;
        it != end; ++it) {
      int line = 0;
      try { line = std::stoi((*it)[1].str()); }
      catch (const std::out_of_range&) { continue; }
      if (std::find(lines.begin(), lines.end(), line) == lines.end())
         lines.push_back(line);
   }
   return lines;
}
