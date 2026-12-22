#ifndef GMAT_REBUILD_ENGINE_HOST_PROTOCOL_HPP
#define GMAT_REBUILD_ENGINE_HOST_PROTOCOL_HPP

#include <cstdint>
#include <mutex>
#include <string>

enum class FrameType : std::uint8_t {
   Ready = 1,
   Log = 2,
   LoadError = 3,
   RunState = 4,
   SolverResult = 5,
   End = 6,
   Command = 16,
};

class Channel {
public:
   explicit Channel(int fd);

   bool send(FrameType type, const std::string& payload);
   bool receive(FrameType& type, std::string& payload);
   void mark_closed();
   bool is_open() const;
   int fd() const { return fd_; }

private:
   int fd_;
   bool open_;
   mutable std::mutex write_mutex_;
};

std::string json_quote(const std::string& value);
std::string json_string(const std::string& key, const std::string& value);

#endif
