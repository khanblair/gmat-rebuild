#include "message_receiver.hpp"

#include <cstdarg>
#include <cstdio>
#include <filesystem>
#include <vector>

HostMessageReceiver::HostMessageReceiver(const std::string& output_directory,
                                         MessageSink sink)
   : sink_(std::move(sink)), log_enabled_(true)
{
   log_name_ = output_directory + "/GmatLog.txt";
   log_file_.open(log_name_, std::ios::out | std::ios::app);
}

HostMessageReceiver::~HostMessageReceiver()
{
   if (log_file_.is_open())
      log_file_.close();
}

void HostMessageReceiver::ShowMessage(const std::string& message)
{
   record(message);
}

void HostMessageReceiver::ShowMessage(const char* format_string, ...)
{
   va_list arguments;
   va_start(arguments, format_string);
   record(format(format_string, arguments));
   va_end(arguments);
}

void HostMessageReceiver::PopupMessage(Gmat::MessageType, const std::string& message)
{
   record(message);
}

void HostMessageReceiver::PopupMessage(Gmat::MessageType, const char* format_string, ...)
{
   va_list arguments;
   va_start(arguments, format_string);
   record(format(format_string, arguments));
   va_end(arguments);
}

std::string HostMessageReceiver::GetLogFileName()
{
   std::lock_guard<std::mutex> lock(mutex_);
   return log_name_;
}

bool HostMessageReceiver::GetLogEnable()
{
   std::lock_guard<std::mutex> lock(mutex_);
   return log_enabled_;
}

void HostMessageReceiver::SetLogEnable(bool flag)
{
   std::lock_guard<std::mutex> lock(mutex_);
   log_enabled_ = flag;
}

void HostMessageReceiver::SetLogPath(const std::string& pathname, bool append)
{
   (void)pathname;
   std::lock_guard<std::mutex> lock(mutex_);
   if (log_file_.is_open())
      log_file_.close();
   log_file_.open(log_name_, std::ios::out | (append ? std::ios::app : std::ios::trunc));
}

void HostMessageReceiver::SetLogFile(const std::string& filename)
{
   std::lock_guard<std::mutex> lock(mutex_);
   if (log_file_.is_open())
      log_file_.close();
   const auto requested = std::filesystem::path(filename).lexically_normal();
   const auto allowed = std::filesystem::path(log_name_).parent_path();
   log_name_ = (requested.parent_path() == allowed ? requested : allowed / requested.filename()).string();
   log_file_.open(log_name_, std::ios::out | std::ios::app);
}

void HostMessageReceiver::LogMessage(const std::string& message)
{
   record(message);
}

void HostMessageReceiver::LogMessage(const char* format_string, ...)
{
   va_list arguments;
   va_start(arguments, format_string);
   record(format(format_string, arguments));
   va_end(arguments);
}

void HostMessageReceiver::ClearMessage()
{
   std::lock_guard<std::mutex> lock(mutex_);
   queue_ = {};
}

std::string HostMessageReceiver::GetMessage()
{
   std::lock_guard<std::mutex> lock(mutex_);
   if (queue_.empty())
      return {};
   std::string message = queue_.front();
   queue_.pop();
   return message;
}

void HostMessageReceiver::PutMessage(const std::string& message)
{
   std::lock_guard<std::mutex> lock(mutex_);
   queue_.push(message);
}

void HostMessageReceiver::ClearMessageQueue()
{
   ClearMessage();
}

void HostMessageReceiver::ToggleConsolePrinting(bool)
{
}

std::string HostMessageReceiver::messages() const
{
   std::lock_guard<std::mutex> lock(mutex_);
   return all_messages_;
}

void HostMessageReceiver::finish_loading()
{
   std::lock_guard<std::mutex> lock(mutex_);
   capturing_ = false;
   all_messages_.clear();
}

bool HostMessageReceiver::solver_failed() const
{
   std::lock_guard<std::mutex> lock(mutex_);
   return solver_failed_;
}

void HostMessageReceiver::record(const std::string& message)
{
   {
      std::lock_guard<std::mutex> lock(mutex_);
      if (capturing_)
         all_messages_ += message;
      if (message.find("Targeting did not converge") != std::string::npos ||
          message.find("Estimation did not converge!") != std::string::npos ||
          message.find("did NOT converge") != std::string::npos)
         solver_failed_ = true;
      if (log_enabled_ && log_file_.is_open()) {
         log_file_ << message;
         log_file_.flush();
      }
   }
   if (sink_)
      sink_(message);
}

std::string HostMessageReceiver::format(const char* message, va_list arguments)
{
   if (message == nullptr)
      return {};
   va_list copy;
   va_copy(copy, arguments);
   const int size = std::vsnprintf(nullptr, 0, message, copy);
   va_end(copy);
   if (size <= 0)
      return {};

   std::vector<char> buffer(static_cast<std::size_t>(size) + 1);
   std::vsnprintf(buffer.data(), buffer.size(), message, arguments);
   return std::string(buffer.data(), static_cast<std::size_t>(size));
}
