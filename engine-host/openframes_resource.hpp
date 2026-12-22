#ifndef GMAT_REBUILD_ENGINE_HOST_OPENFRAMES_RESOURCE_HPP
#define GMAT_REBUILD_ENGINE_HOST_OPENFRAMES_RESOURCE_HPP

#include <string>
#include <vector>

#include "GmatBase.hpp"
#include "openframes_fields.hpp"

// A resource that stores its settings only. It has no window and draws
// nothing: it holds the script values of OpenFramesView, OpenFramesVector and
// OpenFramesSensorMask so that scripts using them load, run and save.
class OpenFramesResource : public GmatBase {
public:
   OpenFramesResource(const std::string& typeName, const std::string& name);
   OpenFramesResource(const OpenFramesResource& other);
   ~OpenFramesResource() override;

   // Settings list for one of the three type names. Empty for other names.
   static std::vector<OpenFramesField> FieldsFor(const std::string& typeName);

   GmatBase* Clone() const override;
   void Copy(const GmatBase* orig) override;
   bool RenameRefObject(const UnsignedInt type, const std::string& oldName,
                        const std::string& newName) override;
   bool HasLocalClones() override;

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
   bool SetStringParameter(const Integer id, const std::string& value,
                           const Integer index) override;
   const StringArray& GetStringArrayParameter(const Integer id) const override;
   std::string GetOnOffParameter(const Integer id) const override;
   bool SetOnOffParameter(const Integer id, const std::string& value) override;
   bool GetBooleanParameter(const Integer id) const override;
   bool SetBooleanParameter(const Integer id, const bool value) override;
   const BooleanArray& GetBooleanArrayParameter(const Integer id) const override;
   bool SetBooleanArrayParameter(const Integer id, const BooleanArray& valueArray) override;
   const Rvector& GetRvectorParameter(const Integer id) const override;
   const Rvector& SetRvectorParameter(const Integer id, const Rvector& value) override;

private:
   // True when the id is one of this resource's settings (not a GmatBase id).
   bool IsField(const Integer id) const;
   // The index into values_ for a setting id. Throws for any other id.
   Integer FieldIndex(const Integer id) const;

   OpenFramesFieldValues values_;
};

#endif
