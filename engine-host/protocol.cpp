#include "protocol.hpp"

#include <cerrno>
#include <cstring>
#include <stdexcept>
#include <vector>
#include <sys/socket.h>
#include <unistd.h>

namespace {

bool write_all(int fd, const void* data, std::size_t size, bool droppable,
               bool& dropped)
{
   const auto* bytes = static_cast<const std::uint8_t*>(data);
   bool started = false;
   while (size > 0) {
      const ssize_t written = ::write(fd, bytes, size);
      if (written > 0) {
         started = true;
         bytes += written;
         size -= static_cast<std::size_t>(written);
      } else if (written < 0 && errno == EINTR) {
         continue;
      } else if (written < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) {
         if (droppable && !started) {
            dropped = true;
            return false;
         }
         continue;
      } else {
         return false;
      }
   }
   return true;
}

bool read_all(int fd, void* data, std::size_t size)
{
   auto* bytes = static_cast<std::uint8_t*>(data);
   while (size > 0) {
      const ssize_t read_count = ::read(fd, bytes, size);
      if (read_count > 0) {
         bytes += read_count;
         size -= static_cast<std::size_t>(read_count);
      } else if (read_count < 0 && errno == EINTR) {
         continue;
      } else {
         return false;
      }
   }
   return true;
}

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

Channel::Channel(int fd) : fd_(fd), open_(true)
{
   int enabled = 1;
   ::setsockopt(fd_, SOL_SOCKET, SO_NOSIGPIPE, &enabled, sizeof(enabled));
   timeval timeout{0, 100000};
   ::setsockopt(fd_, SOL_SOCKET, SO_SNDTIMEO, &timeout, sizeof(timeout));
}

bool Channel::send(FrameType type, const std::string& payload)
{
   if (payload.size() + 1 > 16 * 1024 * 1024)
      return false;
   const std::uint32_t frame_length = static_cast<std::uint32_t>(payload.size() + 1);

   std::lock_guard<std::mutex> lock(write_mutex_);
   if (!open_)
      return false;

   const std::uint8_t frame_type = static_cast<std::uint8_t>(type);
   std::vector<std::uint8_t> frame(sizeof(frame_length) + 1 + payload.size());
   std::memcpy(frame.data(), &frame_length, sizeof(frame_length));
   frame[sizeof(frame_length)] = frame_type;
   std::memcpy(frame.data() + sizeof(frame_length) + 1, payload.data(), payload.size());
   bool dropped = false;
   if (!write_all(fd_, frame.data(), frame.size(), type == FrameType::Log, dropped)) {
      if (dropped)
         return true;
      open_ = false;
      return false;
   }
   return true;
}

bool Channel::receive(FrameType& type, std::string& payload)
{
   std::uint32_t frame_length = 0;
   if (!read_all(fd_, &frame_length, sizeof(frame_length))) {
      mark_closed();
      return false;
   }
   if (frame_length == 0 || frame_length > 16 * 1024 * 1024)
      throw std::runtime_error("invalid control frame length");

   std::uint8_t frame_type = 0;
   if (!read_all(fd_, &frame_type, sizeof(frame_type))) {
      mark_closed();
      return false;
   }
   payload.assign(frame_length - 1, '\0');
   if (!payload.empty() && !read_all(fd_, payload.data(), payload.size())) {
      mark_closed();
      return false;
   }
   type = static_cast<FrameType>(frame_type);
   return true;
}

void Channel::mark_closed()
{
   std::lock_guard<std::mutex> lock(write_mutex_);
   open_ = false;
}

bool Channel::is_open() const
{
   std::lock_guard<std::mutex> lock(write_mutex_);
   return open_;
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
