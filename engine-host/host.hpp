#ifndef GMAT_REBUILD_ENGINE_HOST_HOST_HPP
#define GMAT_REBUILD_ENGINE_HOST_HOST_HPP

#include <atomic>
#include <condition_variable>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

#include "Moderator.hpp"
#include "message_receiver.hpp"
#include "plot_receiver.hpp"
#include "protocol.hpp"
#include "solver_progress.hpp"
#include "ui_hook.hpp"

class EngineHost {
public:
   // data_directory is the GMAT data folder of the user's install (`<gmat>/data`). When it is
   // empty, the startup file keeps the engine folder's own data (development).
   // samples_directory is the install's samples folder, or empty.
   EngineHost(const std::string& engine_directory,
              const std::string& script_path,
              const std::string& output_directory,
              Channel& channel,
              const std::string& data_directory = std::string(),
              const std::string& samples_directory = std::string());
   ~EngineHost();

   bool initialize();
   bool serve();
   void stop();

private:
   void run_mission();
   bool check_mission();
   void describe_mission();
   void answer_summary(const std::string& payload);
   bool answer_sequence(const std::string& payload);
   void wait_for_mission();
   void finish_run_state();
   void wait_if_paused();
   void on_engine_interrupt();
   bool send_plot_frame(FrameType type, const std::string& payload, std::size_t points);
   void send_load_error();
   void send_solver_results();
   void send_state(const std::string& state);
   void send_end(const std::string& status, int engine_status);
   void request_stop();
   void request_pause();
   void request_resume();
   bool write_startup_file(const std::string& path);
   std::string startup_line(const std::string& line) const;
   std::string engine_path_for_gmat() const;
   std::string working_directory() const;
   std::string link_in_output(const char* name, const std::string& target) const;
   static std::vector<int> line_numbers(const std::string& text);

   std::string engine_directory_;
   std::string engine_root_;   // engine_directory_, or a link to it. GMAT gets this one.
   std::string script_path_;
   std::string output_directory_;
   std::string data_directory_;
   std::string samples_directory_;
   Channel& channel_;
   HostMessageReceiver receiver_;
   HostPlotReceiver plot_receiver_;
   SolverProgressRegistry solver_progress_;
   Moderator* moderator_ = nullptr;
   HostUiHook* ui_hook_ = nullptr;
   std::thread mission_thread_;
   std::mutex state_mutex_;
   std::condition_variable state_changed_;
   std::atomic<bool> stop_requested_{false};
   std::atomic<bool> run_active_{false};
   std::atomic<bool> run_started_{false};
   std::atomic<bool> ended_{false};
   std::atomic<bool> run_completed_{false};
   bool pause_requested_ = false;
   bool paused_ = false;
   bool run_finished_ = false;
   bool run_used_ = false;
   bool initialized_ = false;
};

#endif
