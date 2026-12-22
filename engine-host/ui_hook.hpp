#ifndef GMAT_REBUILD_ENGINE_HOST_UI_HOOK_HPP
#define GMAT_REBUILD_ENGINE_HOST_UI_HOOK_HPP

#include <functional>
#include <mutex>

#include "ScriptInterpreter.hpp"

class HostUiHook final : public ScriptInterpreter {
public:
   HostUiHook() = default;
   ~HostUiHook() override = default;

   void set_callback(std::function<void()> on_interrupt);
   void SetInputFocus() override;

private:
   std::mutex mutex_;
   std::function<void()> on_interrupt_;
};

#endif
