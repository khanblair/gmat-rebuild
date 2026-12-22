#include "ui_hook.hpp"

#include <utility>

void HostUiHook::set_callback(std::function<void()> on_interrupt)
{
   std::lock_guard<std::mutex> lock(mutex_);
   on_interrupt_ = std::move(on_interrupt);
}

void HostUiHook::SetInputFocus()
{
   std::function<void()> callback;
   {
      std::lock_guard<std::mutex> lock(mutex_);
      callback = on_interrupt_;
   }
   if (callback)
      callback();
}
