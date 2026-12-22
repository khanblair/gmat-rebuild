#ifndef GMAT_REBUILD_ENGINE_HOST_HOST_HPP
#define GMAT_REBUILD_ENGINE_HOST_HOST_HPP

#include <atomic>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

#include "Moderator.hpp"
#include "message_receiver.hpp"
#include "protocol.hpp"

class EngineHost {
public:
   EngineHost(const std::string& engine_directory,
              const std::string& script_path,
              const std::string& output_directory,
              Channel& channel);
   ~EngineHost();

   bool initialize();
   void serve();
   void stop();

private:
   void run_mission();
   void send_load_error();
   void send_solver_results();
   void send_state(const std::string& state);
   void send_end(const std::string& status, int engine_status);
   void request_stop();
   bool write_startup_file(const std::string& path);
   static std::string command_name(const std::string& json);
   static std::vector<int> line_numbers(const std::string& text);

   std::string engine_directory_;
   std::string script_path_;
   std::string output_directory_;
   Channel& channel_;
   HostMessageReceiver receiver_;
   Moderator* moderator_;
   std::thread mission_thread_;
   std::atomic<bool> stop_requested_;
   std::atomic<bool> run_active_;
   std::atomic<bool> run_started_{false};
   std::atomic<bool> ended_{false};
   bool run_used_ = false;
   bool initialized_;
};

#endif
