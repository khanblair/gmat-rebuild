#include <cerrno>
#include <climits>
#include <cstdlib>
#include <filesystem>
#include <iostream>
#include <string>
#include <sys/types.h>
#include <unistd.h>

#include "host.hpp"

namespace {

void usage(const char* program)
{
   std::cerr << "usage: " << program
             << " <engine-folder> <script-path> <socket-fd> <output-folder>\n";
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

}  // namespace

int main(int argc, char** argv)
{
   if (argc != 5) {
      usage(argv[0]);
      return 2;
   }

   int socket_fd = -1;
   if (!parse_fd(argv[3], socket_fd)) {
      std::cerr << "socket-fd must be a non-negative integer\n";
      return 2;
   }

   try {
      const std::string engine_folder = std::filesystem::absolute(argv[1]).string();
      const std::string script_path = std::filesystem::absolute(argv[2]).string();
      const std::string output_folder = std::filesystem::absolute(argv[4]).string();
      std::filesystem::create_directories(output_folder);

      Channel channel(socket_fd);
      EngineHost host(engine_folder, script_path, output_folder, channel);
      if (!host.initialize()) {
         channel.send(FrameType::LoadError,
                      "{\"message\":\"GMAT engine initialization failed\",\"lines\":[]}");
         channel.send(FrameType::End, "{\"status\":\"load-error\",\"engine_status\":-1}");
         return 1;
      }
      host.serve();
      host.stop();
      return 0;
   } catch (const std::exception& exception) {
      std::cerr << "engine-host: " << exception.what() << '\n';
      return 1;
   }
}
