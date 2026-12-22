#include "openframes_factory.hpp"

#include "FactoryManager.hpp"
#include "GmatType.hpp"
#include "openframes_interface.hpp"
#include "openframes_resource.hpp"

OpenFramesInterfaceFactory::OpenFramesInterfaceFactory()
   : Factory(Gmat::SUBSCRIBER)
{
   creatables.push_back("OpenFramesInterface");
   overrides.push_back("OpenFramesInterface");
}

OpenFramesInterfaceFactory::~OpenFramesInterfaceFactory()
{
}

GmatBase* OpenFramesInterfaceFactory::CreateObject(const std::string& ofType,
                                                   const std::string& withName)
{
   return CreateSubscriber(ofType, withName);
}

Subscriber* OpenFramesInterfaceFactory::CreateSubscriber(const std::string& ofType,
                                                         const std::string& withName)
{
   if (ofType != "OpenFramesInterface")
      return nullptr;
   return new OpenFramesInterface(withName);
}

OpenFramesResourceFactory::OpenFramesResourceFactory(const std::string& typeName)
   : Factory(GmatType::RegisterType(typeName)), typeName_(typeName)
{
   creatables.push_back(typeName_);
   overrides.push_back(typeName_);
}

OpenFramesResourceFactory::~OpenFramesResourceFactory()
{
}

GmatBase* OpenFramesResourceFactory::CreateObject(const std::string& ofType,
                                                  const std::string& withName)
{
   if (ofType != typeName_)
      return nullptr;
   return new OpenFramesResource(ofType, withName);
}

void RegisterOpenFramesTypes()
{
   FactoryManager* manager = FactoryManager::Instance();
   manager->RegisterFactory(new OpenFramesInterfaceFactory());
   manager->RegisterFactory(new OpenFramesResourceFactory("OpenFramesView"));
   manager->RegisterFactory(new OpenFramesResourceFactory("OpenFramesVector"));
   manager->RegisterFactory(new OpenFramesResourceFactory("OpenFramesSensorMask"));
}
