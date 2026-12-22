#ifndef GMAT_REBUILD_ENGINE_HOST_OPENFRAMES_INTERFACE_HPP
#define GMAT_REBUILD_ENGINE_HOST_OPENFRAMES_INTERFACE_HPP

#include <string>
#include <vector>

#include "OrbitView.hpp"
#include "openframes_fields.hpp"

// OpenFramesInterface without its window. It is an OrbitView, so it sends the
// same plot points through PlotReceiver that the engine host already forwards.
// Only the settings a stock script uses are accepted, under the OpenFrames
// names: OrbitView settings keep their own meaning, and the other settings
// are stored with no effect yet. Every other name is an unknown field.
class OpenFramesInterface : public OrbitView {
public:
   explicit OpenFramesInterface(const std::string& name);
   OpenFramesInterface(const OpenFramesInterface& other);
   ~OpenFramesInterface() override;

   // Settings this type adds to the OrbitView list.
   static std::vector<OpenFramesField> ExtraFields();

   GmatBase* Clone() const override;
   void Copy(const GmatBase* orig) override;

   std::string GetParameterText(const Integer id) const override;
   Integer GetParameterID(const std::string& str) const override;
   Gmat::ParameterType GetParameterType(const Integer id) const override;
   bool IsParameterReadOnly(const Integer id) const override;

   Real GetRealParameter(const Integer id) const override;
   Real SetRealParameter(const Integer id, const Real value) override;
   Real SetRealParameter(const Integer id, const Real value, const Integer index) override;
   Real GetRealParameter(const Integer id, const Integer index) const override;
   bool IsSquareBracketAllowedInSetting(const Integer id) const override;
   Integer GetIntegerParameter(const Integer id) const override;
   Integer SetIntegerParameter(const Integer id, const Integer value) override;
   std::string GetStringParameter(const Integer id) const override;
   bool SetStringParameter(const Integer id, const std::string& value) override;
   bool SetStringParameter(const Integer id, const char* value) override;
   std::string GetOnOffParameter(const Integer id) const override;
   bool SetOnOffParameter(const Integer id, const std::string& value) override;
   bool SetStringParameter(const Integer id, const std::string& value,
                           const Integer index) override;
   const StringArray& GetStringArrayParameter(const Integer id) const override;
   bool GetBooleanParameter(const Integer id) const override;
   bool SetBooleanParameter(const Integer id, const bool value) override;
   const BooleanArray& GetBooleanArrayParameter(const Integer id) const override;
   bool SetBooleanArrayParameter(const Integer id, const BooleanArray& valueArray) override;
   const Rvector& GetRvectorParameter(const Integer id) const override;
   const Rvector& SetRvectorParameter(const Integer id, const Rvector& value) override;

private:
   // True when the OrbitView setting with this name keeps its meaning here.
   static bool IsOrbitViewSetting(const std::string& name);
   bool IsExtra(const Integer id) const;
   Integer ExtraIndex(const Integer id) const;

   OpenFramesFieldValues extras_;
};

#endif
