#ifndef GMAT_REBUILD_ENGINE_HOST_PROTOCOL_HPP
#define GMAT_REBUILD_ENGINE_HOST_PROTOCOL_HPP

#include <atomic>
#include <chrono>
#include <condition_variable>
#include <cstdint>
#include <deque>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

enum class FrameType : std::uint8_t {
   Ready = 1, Log = 2, LoadError = 3, RunState = 4, SolverResult = 5,
   End = 6, PlotOpen = 7, PlotPoints = 8, PlotEnd = 9, CheckResult = 10,
   Describe = 11, Summary = 12, Sequence = 13, SolverProgress = 14, Command = 16,
};

enum class PlotSendResult {
   Sent,
   Paused,
   Closed,
};

enum class ReceiveStatus {
   Frame,
   Incomplete,
   Closed,
   Invalid,
};

class Channel {
public:
   explicit Channel(int fd);
   ~Channel();
   bool send(FrameType type, const std::string& payload, std::size_t points = 0);
   PlotSendResult send_plot(FrameType type, const std::string& payload,
                            std::size_t points = 0);
   bool send_end(const std::string& status, int engine_status,
                 std::size_t receiver_dropped);
   ReceiveStatus try_receive(FrameType& type, std::string& payload, std::string& error);
   void mark_closed();
   bool is_open() const;
   void set_pause_pending(bool pending);
   void stop_plot_writes();
   std::size_t dropped_points() const;
   int fd() const { return fd_; }

private:
   struct Outgoing {
      FrameType type;
      std::string payload;
      std::size_t points;
   };
   void write_loop();
   bool write_frame(const Outgoing& item);
   bool write_timed_out();
   int fd_;
   std::atomic<bool> open_{true};
   std::atomic<std::size_t> dropped_{0};
   std::mutex mutex_;
   std::condition_variable changed_;
   std::deque<Outgoing> queue_;
   std::vector<std::uint8_t> recv_buffer_;
   bool stopping_ = false;
   bool draining_ = false;
   bool writing_ = false;
   bool end_queued_ = false;
   bool pause_pending_ = false;
   bool has_deadline_ = false;
   std::chrono::steady_clock::time_point write_deadline_;
   std::thread writer_;
};

std::string json_quote(const std::string& value);
std::string json_string(const std::string& key, const std::string& value);
std::string control_action(const std::string& json);

#endif
