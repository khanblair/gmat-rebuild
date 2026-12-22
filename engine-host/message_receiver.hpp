#ifndef GMAT_REBUILD_ENGINE_HOST_MESSAGE_RECEIVER_HPP
#define GMAT_REBUILD_ENGINE_HOST_MESSAGE_RECEIVER_HPP

#include <fstream>
#include <functional>
#include <mutex>
#include <queue>
#include <string>

#include "MessageReceiver.hpp"

class HostMessageReceiver final : public MessageReceiver {
public:
   using MessageSink = std::function<void(const std::string&)>;

   HostMessageReceiver(const std::string& output_directory, MessageSink sink);
   ~HostMessageReceiver() override;

   void ShowMessage(const std::string& message) override;
   void ShowMessage(const char* format, ...) override;
   void PopupMessage(Gmat::MessageType type, const std::string& message) override;
   void PopupMessage(Gmat::MessageType type, const char* format, ...) override;

   std::string GetLogFileName() override;
   bool GetLogEnable() override;
   void SetLogEnable(bool flag) override;
   void SetLogPath(const std::string& pathname, bool append = false) override;
   void SetLogFile(const std::string& filename) override;
   void LogMessage(const std::string& message) override;
   void LogMessage(const char* format, ...) override;
   void ClearMessage() override;
   std::string GetMessage() override;
   void PutMessage(const std::string& message) override;
   void ClearMessageQueue() override;
   void ToggleConsolePrinting(bool print_to_console) override;

   std::string messages() const;
   void finish_loading();
   bool solver_failed() const;
   bool include_missing() const;

private:
   void record(const std::string& message);
   static std::string format(const char* message, va_list arguments);

   MessageSink sink_;
   mutable std::mutex mutex_;
   std::queue<std::string> queue_;
   std::string all_messages_;
   bool capturing_ = true;
   bool solver_failed_ = false;
   bool include_missing_ = false;
   std::string log_name_;
   std::ofstream log_file_;
   bool log_enabled_;
};

#endif
