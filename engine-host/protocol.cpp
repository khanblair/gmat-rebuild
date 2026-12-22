#include "protocol.hpp"

#include <cerrno>
#include <cstddef>
#include <cstring>
#include <mutex>
#include <regex>
#include <vector>
#include <sys/socket.h>
#include <unistd.h>

namespace {

constexpr std::uint32_t kMaxControlPayload = 1024;
constexpr std::uint32_t kMaxControlFrameLength = 1 + kMaxControlPayload;
constexpr std::uint32_t kMaxHostFrameLength = 16 * 1024 * 1024;

std::size_t valid_utf8_length(const std::string& value, std::size_t index)
{
   const auto first = static_cast<unsigned char>(value[index]);
   const std::size_t length = first >= 0xc2 && first <= 0xdf ? 2 :
                              first >= 0xe0 && first <= 0xef ? 3 :
                              first >= 0xf0 && first <= 0xf4 ? 4 : 0;
   if (length == 0 || index + length > value.size())
      return 0;
   for (std::size_t offset = 1; offset < length; ++offset) {
      const auto next = static_cast<unsigned char>(value[index + offset]);
      if (next < 0x80 || next > 0xbf)
         return 0;
   }
   const auto second = static_cast<unsigned char>(value[index + 1]);
   if ((first == 0xe0 && second < 0xa0) ||
       (first == 0xed && second > 0x9f) ||
       (first == 0xf0 && second < 0x90) ||
       (first == 0xf4 && second > 0x8f))
      return 0;
   return length;
}

}  // namespace

Channel::Channel(int fd) : fd_(fd)
{
   int enabled = 1;
   ::setsockopt(fd_, SOL_SOCKET, SO_NOSIGPIPE, &enabled, sizeof(enabled));
   timeval timeout{0, 100000};
   ::setsockopt(fd_, SOL_SOCKET, SO_SNDTIMEO, &timeout, sizeof(timeout));
   writer_ = std::thread(&Channel::write_loop, this);
}

Channel::~Channel()
{
   {
      std::unique_lock<std::mutex> lock(mutex_);
      if (open_) {
         draining_ = true;
         const auto drain_deadline =
            std::chrono::steady_clock::now() + std::chrono::seconds(5);
         if (!has_deadline_ || drain_deadline < write_deadline_) {
            write_deadline_ = drain_deadline;
            has_deadline_ = true;
         }
         changed_.notify_all();
         changed_.wait_until(lock, write_deadline_, [this] {
            return !open_ || (queue_.empty() && !writing_);
         });
         open_ = false;
      }
   }
   changed_.notify_all();
   ::shutdown(fd_, SHUT_RDWR);
   if (writer_.joinable())
      writer_.join();
}

bool Channel::send(FrameType type, const std::string& payload, std::size_t points)
{
   if (payload.size() + 1 > 16 * 1024 * 1024)
      return false;
   std::unique_lock<std::mutex> lock(mutex_);
   const bool plot = type == FrameType::PlotOpen || type == FrameType::PlotPoints ||
                     type == FrameType::PlotEnd;
   if (plot) {
      changed_.wait(lock, [this] { return !open_ || stopping_ || queue_.size() < 32; });
      if (stopping_ || !open_)
         return false;
   } else if (type == FrameType::Log) {
      if (!open_ || end_queued_ || queue_.size() >= 64)
         return false;
   } else if (type == FrameType::RunState) {
      if (queue_.size() >= 64) {
         for (auto it = queue_.begin(); it != queue_.end(); ++it) {
            if (it->type == FrameType::Log) {
               queue_.erase(it);
               break;
            }
         }
      }
      changed_.wait(lock, [this] { return !open_ || queue_.size() < 64; });
      if (!open_)
         return false;
   } else {
      changed_.wait(lock, [this] { return !open_ || queue_.size() < 64; });
      if (!open_)
         return false;
      if (type == FrameType::End)
         end_queued_ = true;
   }
   queue_.push_back({type, payload, points});
   lock.unlock();
   changed_.notify_all();
   return true;
}

PlotSendResult Channel::send_plot(FrameType type, const std::string& payload,
                                  std::size_t points)
{
   if (payload.size() + 1 > 16 * 1024 * 1024)
      return PlotSendResult::Closed;
   std::unique_lock<std::mutex> lock(mutex_);
   changed_.wait(lock, [this] {
      return !open_ || stopping_ || pause_pending_ || queue_.size() < 32;
   });
   if (!open_ || stopping_)
      return PlotSendResult::Closed;
   if (pause_pending_)
      return PlotSendResult::Paused;
   queue_.push_back({type, payload, points});
   lock.unlock();
   changed_.notify_all();
   return PlotSendResult::Sent;
}

bool Channel::send_end(const std::string& status, int engine_status,
                       std::size_t receiver_dropped)
{
   std::unique_lock<std::mutex> lock(mutex_);
   changed_.wait(lock, [this] { return !open_ || queue_.size() < 64; });
   if (!open_)
      return false;
   const std::string final_status =
      (status == "completed" && stopping_) ? "stopped" : status;
   const std::size_t total_dropped = receiver_dropped + dropped_.load();
   const std::string payload =
      "{" + json_string("status", final_status) +
      ",\"engine_status\":" + std::to_string(engine_status) +
      ",\"plot_points_dropped\":" + std::to_string(total_dropped) + "}";
   if (payload.size() + 1 > 16 * 1024 * 1024)
      return false;
   end_queued_ = true;
   queue_.push_back({FrameType::End, payload, 0});
   lock.unlock();
   changed_.notify_all();
   return true;
}

void Channel::write_loop()
{
   while (true) {
      Outgoing item;
      {
         std::unique_lock<std::mutex> lock(mutex_);
         changed_.wait(lock, [this] { return !open_ || !queue_.empty() || draining_; });
         if (!open_)
            return;
         if (queue_.empty()) {
            if (draining_) {
               changed_.notify_all();
               return;
            }
            continue;
         }
         item = std::move(queue_.front());
         queue_.pop_front();
         writing_ = true;
      }
      changed_.notify_all();
      const bool ok = write_frame(item);
      {
         std::lock_guard<std::mutex> lock(mutex_);
         writing_ = false;
         if (!ok)
            open_ = false;
      }
      changed_.notify_all();
      if (!ok)
         return;
   }
}

bool Channel::write_frame(const Outgoing& item)
{
   const std::uint32_t length = static_cast<std::uint32_t>(item.payload.size() + 1);
   std::vector<std::uint8_t> frame(sizeof(length) + length);
   std::memcpy(frame.data(), &length, sizeof(length));
   frame[sizeof(length)] = static_cast<std::uint8_t>(item.type);
   std::memcpy(frame.data() + sizeof(length) + 1, item.payload.data(), item.payload.size());
   std::size_t offset = 0;
   while (offset < frame.size()) {
      const ssize_t count = ::write(fd_, frame.data() + offset, frame.size() - offset);
      if (count > 0) {
         offset += static_cast<std::size_t>(count);
      } else if (count < 0 && errno == EINTR) {
         continue;
      } else if (count < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
         if (write_timed_out())
            return false;
      } else {
         return false;
      }
   }
   return true;
}

bool Channel::write_timed_out()
{
   std::lock_guard<std::mutex> lock(mutex_);
   return !open_ || (has_deadline_ && std::chrono::steady_clock::now() >= write_deadline_);
}

ReceiveStatus Channel::try_receive(FrameType& type, std::string& payload,
                                   std::string& error)
{
   while (true) {
      if (recv_buffer_.size() >= sizeof(std::uint32_t)) {
         std::uint32_t frame_length = 0;
         std::memcpy(&frame_length, recv_buffer_.data(), sizeof(frame_length));
         if (frame_length == 0 || frame_length > kMaxControlFrameLength) {
            error = frame_length == 0 || frame_length > kMaxHostFrameLength
                       ? "invalid control frame length"
                       : "control frame payload exceeds 1024 bytes";
            return ReceiveStatus::Invalid;
         }
         const std::size_t total = sizeof(frame_length) + frame_length;
         if (recv_buffer_.size() >= total) {
            type = static_cast<FrameType>(recv_buffer_[sizeof(frame_length)]);
            payload.assign(reinterpret_cast<const char*>(
                              recv_buffer_.data() + sizeof(frame_length) + 1),
                           frame_length - 1);
            recv_buffer_.erase(recv_buffer_.begin(),
                               recv_buffer_.begin() + static_cast<std::ptrdiff_t>(total));
            return ReceiveStatus::Frame;
         }
      }

      std::size_t want = sizeof(std::uint32_t) - recv_buffer_.size();
      if (recv_buffer_.size() >= sizeof(std::uint32_t)) {
         std::uint32_t frame_length = 0;
         std::memcpy(&frame_length, recv_buffer_.data(), sizeof(frame_length));
         want = sizeof(frame_length) + frame_length - recv_buffer_.size();
      }
      std::uint8_t chunk[sizeof(std::uint32_t) + kMaxControlFrameLength];
      const ssize_t count = ::recv(fd_, chunk, want, MSG_DONTWAIT);
      if (count > 0) {
         recv_buffer_.insert(recv_buffer_.end(), chunk, chunk + count);
         continue;
      }
      if (count < 0 && errno == EINTR)
         continue;
      if (count < 0 && (errno == EAGAIN || errno == EWOULDBLOCK))
         return ReceiveStatus::Incomplete;
      mark_closed();
      return ReceiveStatus::Closed;
   }
}

void Channel::mark_closed()
{
   {
      std::lock_guard<std::mutex> lock(mutex_);
      open_ = false;
   }
   changed_.notify_all();
}

bool Channel::is_open() const
{
   return open_;
}

void Channel::set_pause_pending(bool pending)
{
   {
      std::lock_guard<std::mutex> lock(mutex_);
      pause_pending_ = pending;
   }
   changed_.notify_all();
}

void Channel::stop_plot_writes()
{
   {
      std::lock_guard<std::mutex> lock(mutex_);
      pause_pending_ = false;
      if (stopping_) {
         changed_.notify_all();
         return;
      }
      stopping_ = true;
      const auto deadline =
         std::chrono::steady_clock::now() + std::chrono::seconds(5);
      if (!has_deadline_ || deadline < write_deadline_) {
         write_deadline_ = deadline;
         has_deadline_ = true;
      }
      if (!end_queued_) {
         for (auto it = queue_.begin(); it != queue_.end();) {
            if (it->type == FrameType::PlotPoints || it->type == FrameType::PlotOpen ||
                it->type == FrameType::PlotEnd) {
               dropped_ += it->points;
               it = queue_.erase(it);
            } else {
               ++it;
            }
         }
      }
   }
   changed_.notify_all();
}

std::size_t Channel::dropped_points() const
{
   return dropped_;
}

std::string json_quote(const std::string& value)
{
   std::string result = "\"";
   for (std::size_t index = 0; index < value.size(); ++index) {
      const auto character = static_cast<unsigned char>(value[index]);
      switch (character) {
      case '"': result += "\\\""; break;
      case '\\': result += "\\\\"; break;
      case '\b': result += "\\b"; break;
      case '\f': result += "\\f"; break;
      case '\n': result += "\\n"; break;
      case '\r': result += "\\r"; break;
      case '\t': result += "\\t"; break;
      default:
         if (character < 0x20) {
            static const char digits[] = "0123456789abcdef";
            result += "\\u00";
            result += digits[character >> 4];
            result += digits[character & 0x0f];
         } else if (character < 0x80) {
            result += static_cast<char>(character);
         } else {
            const std::size_t length = valid_utf8_length(value, index);
            if (length == 0)
               result += "\\uFFFD";
            else {
               result.append(value, index, length);
               index += length - 1;
            }
         }
      }
   }
   result += '"';
   return result;
}

std::string json_string(const std::string& key, const std::string& value)
{
   return json_quote(key) + ":" + json_quote(value);
}

// Returns the action name of a control payload, or "" when it is not a known action.
// The `summary` payload has more fields; summary.cpp checks those. A `sequence`
// payload is routed whatever its fields; sequence.cpp refuses a malformed one.
std::string control_action(const std::string& json)
{
   static const std::regex action_regex(
      "^\\s*\\{\\s*\\\"action\\\"\\s*:\\s*\\\"(run|check|describe|pause|resume|stop)\\\"\\s*\\}\\s*$");
   static const std::regex summary_regex(
      "^\\s*\\{\\s*\\\"action\\\"\\s*:\\s*\\\"summary\\\"[^{}]*\\}\\s*$");
   static const std::regex sequence_regex(
      "^\\s*\\{\\s*\\\"action\\\"\\s*:\\s*\\\"sequence\\\"[^{}]*\\}\\s*$");
   std::smatch match;
   if (std::regex_match(json, match, action_regex))
      return match[1].str();
   if (std::regex_match(json, summary_regex))
      return "summary";
   if (std::regex_match(json, sequence_regex))
      return "sequence";
   return {};
}
