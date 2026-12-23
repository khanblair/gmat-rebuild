#include <algorithm>
#include <cerrno>
#include <climits>
#include <cstdlib>
#include <fcntl.h>
#include <filesystem>
#include <iostream>
#include <string>
#include <sys/types.h>
#include <unistd.h>

#include "BaseException.hpp"
#include "host.hpp"
#include "openframes_factory.hpp"

namespace {

void usage(const char* program)
{
   std::cerr << "usage: " << program
             << " <engine-folder> <script-path> <socket-fd> <output-folder> [gmat-data-folder] [gmat-samples-folder]\n";
}

// A control character in a path would add lines to the GMAT startup file.
bool has_control_character(const std::string& text)
{
   return std::any_of(text.begin(), text.end(), [](char c) {
      const auto byte = static_cast<unsigned char>(c);
      return byte < 0x20 || byte == 0x7f;
   });
}

bool parse_fd(const char* text, int& fd)
{
   char* end = nullptr;
   errno = 0;
   const long value = std::strtol(text, &end, 10);
   if (errno != 0 || end == text || *end != '\0' || value < 0 || value > INT_MAX)
      return false;
   fd = static_cast<int>(value);
   return true;
}

int detach_stdin_socket(int fd)
{
   if (fd != STDIN_FILENO)
      return fd;
   const int moved = ::fcntl(fd, F_DUPFD_CLOEXEC, 3);
   if (moved < 0)
      return -1;
   const int dev_null = ::open("/dev/null", O_RDONLY);
   if (dev_null < 0) {
      ::close(moved);
      return -1;
   }
   if (::dup2(dev_null, STDIN_FILENO) < 0) {
      ::close(dev_null);
      ::close(moved);
      return -1;
   }
   if (dev_null != STDIN_FILENO)
      ::close(dev_null);
   return moved;
}

void send_init_failure(Channel& channel, const std::string& message)
{
   const std::string text = message.empty() ? "GMAT engine initialization failed" : message;
   channel.send(FrameType::LoadError,
                "{" + json_string("message", text) + ",\"lines\":[]}");
   channel.send_end("load-error", -1, 0);
}

}  // namespace

int main(int argc, char** argv)
{
   if (argc < 5 || argc > 7) {
      usage(argv[0]);
      return 2;
   }

   int socket_fd = -1;
   if (!parse_fd(argv[3], socket_fd)) {
      std::cerr << "socket-fd must be a non-negative integer\n";
      return 2;
   }
   socket_fd = detach_stdin_socket(socket_fd);
   if (socket_fd < 0) {
      std::cerr << "engine-host: failed to detach stdin socket\n";
      return 1;
   }

   Channel channel(socket_fd);
   bool initialized = false;
   try {
      const std::string engine_folder = std::filesystem::absolute(argv[1]).string();
      const std::string script_path = std::filesystem::absolute(argv[2]).string();
      const std::string output_folder = std::filesystem::absolute(argv[4]).string();
      std::filesystem::create_directories(output_folder);
      std::string data_folder;
      if (argc >= 6) {
         data_folder = std::filesystem::absolute(argv[5]).string();
         if (has_control_character(data_folder)) {
            send_init_failure(channel, "GMAT data folder name contains a control character");
            return 1;
         }
         if (!std::filesystem::is_directory(data_folder)) {
            send_init_failure(channel, "GMAT data folder cannot be read: " + data_folder);
            return 1;
         }
      }

      const std::string samples_folder =
         argc == 7 ? std::filesystem::absolute(argv[6]).string() : std::string();

      EngineHost host(engine_folder, script_path, output_folder, channel, data_folder,
                      samples_folder);
      if (!host.initialize()) {
         send_init_failure(channel, {});
         return 1;
      }
      initialized = true;
      RegisterOpenFramesTypes();
      const bool protocol_ok = host.serve();
      host.stop();
      return protocol_ok ? 0 : 1;
   } catch (const BaseException& exception) {
      if (!initialized)
         send_init_failure(channel, exception.GetFullMessage());
      else
         std::cerr << "engine-host: " << exception.GetFullMessage() << '\n';
      return 1;
   } catch (const std::exception& exception) {
      if (!initialized)
         send_init_failure(channel, exception.what());
      else
         std::cerr << "engine-host: " << exception.what() << '\n';
      return 1;
   } catch (...) {
      if (!initialized)
         send_init_failure(channel, "GMAT engine initialization threw an unknown exception");
      else
         std::cerr << "engine-host: unknown exception\n";
      return 1;
   }
}
