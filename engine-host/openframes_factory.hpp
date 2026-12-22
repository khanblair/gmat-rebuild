#ifndef GMAT_REBUILD_ENGINE_HOST_OPENFRAMES_FACTORY_HPP
#define GMAT_REBUILD_ENGINE_HOST_OPENFRAMES_FACTORY_HPP

#include <string>

#include "Factory.hpp"

// Creates OpenFramesInterface, the subscriber type.
class OpenFramesInterfaceFactory : public Factory {
public:
   OpenFramesInterfaceFactory();
   ~OpenFramesInterfaceFactory() override;

   GmatBase* CreateObject(const std::string& ofType,
                          const std::string& withName = "") override;
   Subscriber* CreateSubscriber(const std::string& ofType,
                                const std::string& withName = "") override;
};

// Creates one resource type: OpenFramesView, OpenFramesVector or
// OpenFramesSensorMask.
class OpenFramesResourceFactory : public Factory {
public:
   explicit OpenFramesResourceFactory(const std::string& typeName);
   ~OpenFramesResourceFactory() override;

   GmatBase* CreateObject(const std::string& ofType,
                          const std::string& withName = "") override;

private:
   std::string typeName_;
};

// Adds the four OpenFrames types to the engine's factory manager. Call once,
// after the engine has initialized.
void RegisterOpenFramesTypes();

#endif
