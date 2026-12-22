#include "host.hpp"

#include <algorithm>
#include <chrono>
#include <filesystem>
#include <fstream>
#include <fcntl.h>
#include <map>
#include <poll.h>
#include <regex>
#include <set>
#include <sstream>
#include <unistd.h>

#include "GmatCommand.hpp"
#include "GmatGlobal.hpp"
#include "FileManager.hpp"
#include "MessageInterface.hpp"
#include "PlotInterface.hpp"
#include "Solver.hpp"
#include "SolverBranchCommand.hpp"
#include "Validator.hpp"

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

void collect_failed_solver_blocks(GmatCommand* start,
                                  std::map<std::string, int>& failed,
                                  std::set<const GmatCommand*>& visited)
{
   for (GmatCommand* cmd = start; cmd != nullptr; cmd = cmd->GmatCommand::GetNext()) {
      if (!visited.insert(cmd).second)
         break;
      if (auto* branch = dynamic_cast<SolverBranchCommand*>(cmd)) {
         if (auto* solver = dynamic_cast<Solver*>(branch->GetClone(0))) {
            try {
               const int parameter_id = solver->GetParameterID("IntegerSolverStatus");
               if (parameter_id >= 0) {
                  const int block_status = solver->GetIntegerParameter(parameter_id);
                  if (block_status < 0 && block_status != Gmat::UNKNOWN_STATUS)
                     failed[solver->GetName()] = block_status;
               }
            } catch (const BaseException&) {
            }
         }
      }
      for (Integer child_index = 0;; ++child_index) {
         GmatCommand* child = cmd->GetChildCommand(child_index);
         if (child == nullptr)
            break;
         collect_failed_solver_blocks(child, failed, visited);
      }
   }
}

void append_line_matches(const std::string& text, const std::regex& pattern,
                         std::vector<int>& lines)
{
   for (std::sregex_iterator it(text.begin(), text.end(), pattern), end;
        it != end; ++it) {
      int line = 0;
      try { line = std::stoi((*it)[1].str()); }
      catch (const std::out_of_range&) { continue; }
      if (std::find(lines.begin(), lines.end(), line) == lines.end())
         lines.push_back(line);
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
     plot_receiver_([this](FrameType type, const std::string& payload, std::size_t points) {
        return send_plot_frame(type, payload, points);
     })
{
}

EngineHost::~EngineHost()
{
   stop();
   if (ui_hook_ != nullptr)
      ui_hook_->set_callback({});
   PlotInterface::SetPlotReceiver(nullptr);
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
   PlotInterface::SetPlotReceiver(&plot_receiver_);
   GmatGlobal::Instance()->SetBatchMode(true);
   moderator_ = Moderator::Instance();
   if (moderator_ == nullptr || !moderator_->Initialize(startup_file))
      return false;

   FileManager::Instance()->SetAbsPathname("OUTPUT_PATH", output_directory_ + "/");
   FileManager::Instance()->SetAbsPathname("LOG_FILE", output_directory_ + "/GmatLog.txt");
   moderator_->CreateDefaultParameters();
   static HostUiHook* const hook = new HostUiHook();
   Validator::Instance()->SetInterpreter(Moderator::GetScriptInterpreter());
   hook->set_callback([this]() { on_engine_interrupt(); });
   ui_hook_ = hook;
   Moderator::SetUiInterpreter(ui_hook_);
   initialized_ = true;
   const std::string version = GmatGlobal::Instance()->GetGmatVersion();
   channel_.send(FrameType::Ready, "{" + json_string("version", version) + "}");
   return true;
}

bool EngineHost::serve()
{
   bool protocol_ok = true;
   try {
      FrameType type;
      std::string payload;
      std::string error;
      while (channel_.is_open()) {
         pollfd wait_for_input{channel_.fd(), POLLIN, 0};
         const int available = ::poll(&wait_for_input, 1, 10);
         if (stop_requested_ && run_started_ && !ended_)
            moderator_->ChangeRunState("Stop");
         if (available == 0 || (available < 0 && errno == EINTR))
            continue;
         if (available < 0)
            break;
         const ReceiveStatus status = channel_.try_receive(type, payload, error);
         if (status == ReceiveStatus::Incomplete)
            continue;
         if (status == ReceiveStatus::Closed)
            break;
         if (status == ReceiveStatus::Invalid) {
            protocol_ok = false;
            receiver_.ShowMessage("Protocol error: " + error + "\n");
            break;
         }
         if (type != FrameType::Command)
            continue;
         const std::string command = control_action(payload);
         if (command == "run" && !run_used_) {
            run_used_ = true;
            run_active_ = true;
            mission_thread_ = std::thread(&EngineHost::run_mission, this);
         } else if ((command == "check" || command == "describe") && !run_used_) {
            run_used_ = true; if (command == "check") check_mission(); else describe_mission(); break;
         } else if (command == "pause") {
            request_pause();
         } else if (command == "resume") {
            request_resume();
         } else if (command == "summary") {
            answer_summary(payload);
         } else if (command == "sequence") {
            if (answer_sequence(payload)) break;
         } else if (command == "stop") {
            request_stop();
            if (!run_used_) {
               run_used_ = true;
               send_end("stopped", -1);
            }
         }
      }
   } catch (const std::exception& exception) {
      protocol_ok = false;
      receiver_.ShowMessage(std::string("Protocol error: ") + exception.what() + "\n");
   }

   wait_for_mission();
   return protocol_ok;
}

void EngineHost::wait_for_mission() {
   request_stop();
   const auto deadline = std::chrono::steady_clock::now() + std::chrono::seconds(5);
   while (run_active_) {
      if (run_started_)
         moderator_->ChangeRunState("Stop");
      if (std::chrono::steady_clock::now() >= deadline) ::_exit(1);
      std::this_thread::sleep_for(std::chrono::milliseconds(10));
   }
   if (mission_thread_.joinable())
      mission_thread_.join();
}

void EngineHost::stop()
{
   wait_for_mission();
   if (initialized_ && moderator_ != nullptr) {
      moderator_->Finalize();
      initialized_ = false;
   }
}

void EngineHost::finish_run_state()
{
   std::lock_guard<std::mutex> lock(state_mutex_);
   run_started_ = false;
   run_finished_ = true;
   pause_requested_ = false;
   channel_.set_pause_pending(false);
}

void EngineHost::run_mission()
{
   int status = -1;
   send_state("loading");
   try {
      if (!moderator_->InterpretScript(script_path_) || receiver_.include_missing()) {
         send_load_error();
         receiver_.finish_loading();
         send_end("load-error", status);
         run_active_ = false;
         return;
      }
      receiver_.finish_loading();

      bool stopped_early = false;
      {
         std::lock_guard<std::mutex> lock(state_mutex_);
         if (stop_requested_ || !channel_.is_open())
            stopped_early = true;
         else
            run_started_ = true;
      }
      if (stopped_early) {
         send_end("stopped", status);
         run_active_ = false;
         return;
      }
      send_state("running");
      wait_if_paused();
      if (stop_requested_ || !channel_.is_open()) {
         finish_run_state();
         send_end("stopped", status);
         run_active_ = false;
         return;
      }
      status = moderator_->RunMission();
      if (receiver_.include_missing()) status = -1;
      finish_run_state();
      plot_receiver_.finish_all();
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

   finish_run_state();
   plot_receiver_.finish_all();
   if (status == -4)
      send_end("stopped", status);
   else
      send_end(status == 1 ? "completed" : "run-error", status);
   run_active_ = false;
}

void EngineHost::on_engine_interrupt()
{
   if (stop_requested_) {
      if (moderator_ != nullptr)
         moderator_->ChangeRunState("Stop");
      return;
   }
   wait_if_paused();
}

void EngineHost::wait_if_paused()
{
   std::unique_lock<std::mutex> lock(state_mutex_);
   if (!run_started_ || !pause_requested_ || stop_requested_ || paused_)
      return;
   paused_ = true;
   lock.unlock();

   send_state("paused");

   lock.lock();
   state_changed_.wait(lock, [this] {
      return !pause_requested_ || stop_requested_ || !channel_.is_open();
   });
   paused_ = false;
   const bool stopping = stop_requested_ || !channel_.is_open();
   lock.unlock();

   if (stopping) {
      if (run_started_ && moderator_ != nullptr)
         moderator_->ChangeRunState("Stop");
   } else {
      send_state("running");
   }
}

bool EngineHost::send_plot_frame(FrameType type, const std::string& payload,
                                 std::size_t points)
{
   while (true) {
      wait_if_paused();
      const PlotSendResult result = channel_.send_plot(type, payload, points);
      if (result == PlotSendResult::Sent)
         return true;
      if (result == PlotSendResult::Closed)
         return false;
      if (!run_started_)
         channel_.set_pause_pending(false);
   }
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
   std::map<std::string, int> failed_blocks;
   std::set<const GmatCommand*> visited;
   collect_failed_solver_blocks(moderator_->GetFirstCommand(), failed_blocks, visited);
   auto emit = [this](const std::string& name, int status, const std::string& source) {
      channel_.send(FrameType::SolverResult,
                    "{" + json_string("name", name) +
                       "," + json_string("status", solver_status_name(status)) +
                       "," + json_string("source", source) + "}");
   };

   const ObjectMap* objects = moderator_->GetConfiguredObjectMap();
   std::set<std::string> emitted;
   if (objects != nullptr) {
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
         auto failed = failed_blocks.find(entry.first);
         if (failed != failed_blocks.end() && solver_status_name(status) == "converged") {
            status = failed->second;
            source = "engine-object";
         }
         if (receiver_.solver_failed()) {
            status = Gmat::FAILED;
            source = "message-history";
         }
         emitted.insert(entry.first);
         emit(entry.first, status, source);
      }
   }
   for (const auto& entry : failed_blocks) {
      if (emitted.insert(entry.first).second)
         emit(entry.first, entry.second, "engine-object");
   }
   if (emitted.empty() && receiver_.solver_failed())
      emit("unknown", Gmat::FAILED, "message-history");
}

void EngineHost::send_state(const std::string& state)
{
   channel_.send(FrameType::RunState, "{" + json_string("state", state) + "}");
}

void EngineHost::send_end(const std::string& status, int engine_status)
{
   // Set before the end frame is written: a client that reads `end` may ask for a summary at once,
   // and that request must see the run as ended. Nothing reads these flags to decide whether
   // `end` was sent, so the earlier order was not relied on.
   ended_ = true;
   if (status == "completed")
      run_completed_ = true;
   channel_.send_end(status, engine_status, plot_receiver_.dropped_points());
}

void EngineHost::request_stop()
{
   {
      std::lock_guard<std::mutex> lock(state_mutex_);
      stop_requested_ = true;
      pause_requested_ = false;
      channel_.stop_plot_writes();
   }
   state_changed_.notify_all();
   if (run_started_ && moderator_ != nullptr)
      moderator_->ChangeRunState("Stop");
}

void EngineHost::request_pause()
{
   {
      std::lock_guard<std::mutex> lock(state_mutex_);
      if (!run_used_ || run_finished_ || stop_requested_ || ended_ || pause_requested_)
         return;
      pause_requested_ = true;
      channel_.set_pause_pending(true);
   }
   state_changed_.notify_all();
}

void EngineHost::request_resume()
{
   {
      std::lock_guard<std::mutex> lock(state_mutex_);
      if (!run_used_ || run_finished_ || stop_requested_ || ended_ || !pause_requested_)
         return;
      pause_requested_ = false;
      channel_.set_pause_pending(false);
   }
   state_changed_.notify_all();
}

std::vector<int> EngineHost::line_numbers(const std::string& text)
{
   std::vector<int> lines;
   append_line_matches(text, std::regex("[Ll]ine[[:space:]]+([0-9]+)"), lines);
   append_line_matches(text, std::regex("\\\"[[:space:]]*([0-9]+):"), lines);
   return lines;
}
