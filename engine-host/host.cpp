#include "host.hpp"
#include "plugins_off.hpp"

#include <algorithm>
#include <cctype>
#include <chrono>
#include <filesystem>
#include <fstream>
#include <fcntl.h>
#include <poll.h>
#include <regex>
#include <sstream>
#include <unistd.h>

#include "GmatGlobal.hpp"
#include "FileManager.hpp"
#include "MessageInterface.hpp"
#include "PlotInterface.hpp"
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

// Keeps each GMAT error block, in order, and drops the start-up lines before them. The
// client cuts long messages, so the error text has to come first.
std::string error_blocks(const std::string& text)
{
   const std::string marker = "**** ERROR ****";
   std::string result;
   std::size_t start = text.find(marker);
   while (start != std::string::npos) {
      const std::size_t next = text.find(marker, start + marker.size());
      std::string block = text.substr(start, next == std::string::npos ? std::string::npos
                                                                       : next - start);
      while (!block.empty() && std::isspace(static_cast<unsigned char>(block.back())))
         block.pop_back();
      if (!result.empty())
         result += "\n";
      result += block;
      start = next;
   }
   return result;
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
                       Channel& channel,
                       const std::string& data_directory,
                       const std::string& samples_directory)
   : engine_directory_(engine_directory),
     script_path_(script_path),
     output_directory_(output_directory),
     data_directory_(data_directory),
     samples_directory_(samples_directory),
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
   std::ifstream input(engine_root_ + "/bin/gmat_startup_file.txt");
   std::ofstream output(path);
   if (!input || !output)
      return false;
   std::string line;
   while (std::getline(input, line)) {
      if (plugin_is_off(line))
         continue;
      line = startup_line(line);
      output << line << '\n';
   }
   return output.good();
}

std::string EngineHost::startup_line(const std::string& line) const
{
   const auto equals = line.find('=');
   const std::string key = line.substr(0, equals);
   if (key.find("PLUGIN") == 0 && equals != std::string::npos) {
      const auto start = line.find_first_not_of(" \t", equals + 1);
      if (start != std::string::npos)
         return "PLUGIN = " + (std::filesystem::path(engine_root_ + "/bin") /
                line.substr(start)).lexically_normal().string();
   } else if (key.find("ROOT_PATH") == 0) {
      return "ROOT_PATH = " + engine_root_ + "/";
   } else if (key.find("OUTPUT_PATH") == 0) {
      return "OUTPUT_PATH = " + output_directory_ + "/";
   } else if (key.find("LOG_FILE") == 0) {
      return "LOG_FILE = OUTPUT_PATH/GmatLog.txt";
   } else if (!data_directory_.empty() &&
              (key.find("DATA_PATH") == 0 || key.find("FILE_UPDATE_PATH") == 0)) {
      // The user's install supplies the data. The sandbox allows reads from it, never writes.
      return key.substr(0, key.find_last_not_of(" \t") + 1) + " = " + data_directory_ + "/";
   }
   return line;
}

std::string EngineHost::link_in_output(const char* name, const std::string& target) const
{
   const std::filesystem::path links =
      std::filesystem::path(output_directory_) / ".engine-paths";
   std::error_code ignored;   // A missing link shows up as a failed chdir or a failed load.
   std::filesystem::create_directories(links, ignored);
   std::filesystem::create_directory_symlink(target, links / name, ignored);
   return (links / name).string();
}

// On macOS, GMAT cuts a path at its last ".app", so an engine inside the app bundle loses its
// GmatFunction files. A link in the run folder gives GMAT a path without one.
std::string EngineHost::engine_path_for_gmat() const
{
   if (engine_directory_.find(".app/") == std::string::npos)
      return engine_directory_;
   return link_in_output("engine", engine_directory_);
}

// GMAT opens some files as "../data/..." and "../samples/..." from its working folder, past the
// startup file. With the user's install, the host works from a folder in the run folder where
// those two names link to the install. Without one, it works from the engine's own bin folder.
std::string EngineHost::working_directory() const
{
   if (data_directory_.empty())
      return engine_root_ + "/bin";
   link_in_output("data", data_directory_);
   if (!samples_directory_.empty())
      link_in_output("samples", samples_directory_);
   const std::filesystem::path bin =
      std::filesystem::path(output_directory_) / ".engine-paths" / "bin";
   std::error_code ignored;
   std::filesystem::create_directories(bin, ignored);
   return bin.string();
}

bool EngineHost::initialize()
{
   engine_root_ = engine_path_for_gmat();
   const std::string startup_file = output_directory_ + "/gmat_startup_file.txt";
   if (!write_startup_file(startup_file))
      return false;
   const std::string stdout_path = output_directory_ + "/engine-stdout.log";
   const int stdout_fd = ::open(stdout_path.c_str(), O_WRONLY | O_CREAT | O_TRUNC, 0600);
   if (stdout_fd < 0 || ::dup2(stdout_fd, STDOUT_FILENO) < 0)
      return false;
   if (stdout_fd != STDOUT_FILENO)
      ::close(stdout_fd);

   if (::chdir(working_directory().c_str()) != 0)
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
      solver_progress_.attach(moderator_->GetFirstCommand(), channel_);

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
      solver_progress_.finish();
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
   solver_progress_.finish();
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
   const std::string errors = error_blocks(text);
   const std::string message = errors.empty() ? text : errors;
   channel_.send(FrameType::LoadError,
                 "{" + json_string("message", message) +
                    ",\"lines\":" + json_number_list(lines) + "}");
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
