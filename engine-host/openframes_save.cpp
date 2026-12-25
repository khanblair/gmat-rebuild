// Test helper for the OpenFrames resource types. It loads one mission the way
// the engine host does, then writes the loaded objects back as a script with
// GMAT's own writer. It never runs the mission and opens no socket.
//
// usage: openframes-save <engine-folder> <script-path> <saved-script-path> <output-folder>

#include <algorithm>
#include <filesystem>
#include <fstream>
#include <iostream>
#include <string>
#include <unistd.h>

#include "FileManager.hpp"
#include "GmatGlobal.hpp"
#include "MessageInterface.hpp"
#include "Moderator.hpp"
#include "Validator.hpp"
#include "message_receiver.hpp"
#include "openframes_factory.hpp"
#include "plugins_off.hpp"

namespace {

// A control character in a path would add lines to the GMAT startup file.
bool has_control_character(const std::string& text)
{
   return std::any_of(text.begin(), text.end(), [](char c) {
      const auto byte = static_cast<unsigned char>(c);
      return byte < 0x20 || byte == 0x7f;
   });
}

// Same rules as EngineHost::write_startup_file. An empty data folder keeps the engine's data.
std::string startup_line(const std::string& line, const std::string& engine,
                         const std::string& output, const std::string& data)
{
   const auto equals = line.find('=');
   const std::string key = line.substr(0, equals);
   if (key.find("PLUGIN") == 0 && equals != std::string::npos) {
      const auto start = line.find_first_not_of(" \t", equals + 1);
      if (start != std::string::npos)
         return "PLUGIN = " + (std::filesystem::path(engine + "/bin") /
                line.substr(start)).lexically_normal().string();
   } else if (key.find("ROOT_PATH") == 0) {
      return "ROOT_PATH = " + engine + "/";
   } else if (key.find("OUTPUT_PATH") == 0) {
      return "OUTPUT_PATH = " + output + "/";
   } else if (key.find("LOG_FILE") == 0) {
      return "LOG_FILE = OUTPUT_PATH/GmatLog.txt";
   } else if (!data.empty() &&
              (key.find("DATA_PATH") == 0 || key.find("FILE_UPDATE_PATH") == 0)) {
      return key.substr(0, key.find_last_not_of(" \t") + 1) + " = " + data + "/";
   }
   return line;
}

bool write_startup(const std::string& engine, const std::string& output,
                   const std::string& data, const std::string& path)
{
   std::ifstream input(engine + "/bin/gmat_startup_file.txt");
   std::ofstream out(path);
   if (!input || !out)
      return false;
   std::string line;
   while (std::getline(input, line)) {
      if (!plugin_is_off(line))
         out << startup_line(line, engine, output, data) << '\n';
   }
   return out.good();
}

}  // namespace

int main(int argc, char** argv)
{
   if (argc != 5 && argc != 6) {
      std::cerr << "usage: " << argv[0]
                << " <engine-folder> <script-path> <saved-script-path> <output-folder>"
                << " [gmat-data-folder]\n";
      return 2;
   }
   const std::string engine = std::filesystem::absolute(argv[1]).string();
   const std::string script = std::filesystem::absolute(argv[2]).string();
   const std::string saved = std::filesystem::absolute(argv[3]).string();
   const std::string output = std::filesystem::absolute(argv[4]).string();
   const std::string data = argc == 6 ? std::filesystem::absolute(argv[5]).string() : "";
   if (has_control_character(data)) {
      std::cerr << "GMAT data folder name contains a control character\n";
      return 2;
   }
   std::filesystem::create_directories(output);

   const std::string startup = output + "/gmat_startup_file.txt";
   if (!write_startup(engine, output, data, startup)) {
      std::cerr << "could not write the startup file\n";
      return 1;
   }
   if (::chdir((engine + "/bin").c_str()) != 0) {
      std::cerr << "could not enter the engine bin folder\n";
      return 1;
   }
   HostMessageReceiver receiver(output, [](const std::string& message) {
      std::cerr << message;
   });
   MessageInterface::SetMessageReceiver(&receiver);
   GmatGlobal::Instance()->SetBatchMode(true);
   Moderator* moderator = Moderator::Instance();
   if (moderator == nullptr || !moderator->Initialize(startup)) {
      std::cerr << "engine initialization failed\n";
      return 1;
   }
   FileManager::Instance()->SetAbsPathname("OUTPUT_PATH", output + "/");
   FileManager::Instance()->SetAbsPathname("LOG_FILE", output + "/GmatLog.txt");
   moderator->CreateDefaultParameters();
   Validator::Instance()->SetInterpreter(Moderator::GetScriptInterpreter());
   RegisterOpenFramesTypes();

   int status = 0;
   if (!moderator->InterpretScript(script) || receiver.include_missing()) {
      std::cerr << "load failed\n";
      status = 1;
   } else if (!moderator->SaveScript(saved, Gmat::SCRIPTING)) {
      // Exit 3: the script loaded, but GMAT's writer refused it.
      std::cerr << "save failed\n";
      status = 3;
   }
   MessageInterface::SetMessageReceiver(nullptr);
   moderator->Finalize();
   return status;
}
