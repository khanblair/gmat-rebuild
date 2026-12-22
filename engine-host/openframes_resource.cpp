#include "openframes_resource.hpp"

#include "GmatBaseException.hpp"
#include "GmatType.hpp"

namespace {

std::vector<OpenFramesField> view_fields()
{
   return {
      {"ViewFrame", Gmat::STRING_TYPE},
      {"ViewTrajectory", Gmat::ON_OFF_TYPE},
      {"InertialFrame", Gmat::ON_OFF_TYPE},
      {"SetDefaultLocation", Gmat::ON_OFF_TYPE},
      {"SetCurrentLocation", Gmat::ON_OFF_TYPE},
      {"DefaultEye", Gmat::RVECTOR_TYPE, {0.0, 0.0, 30000.0}},
      {"DefaultCenter", Gmat::RVECTOR_TYPE, {0.0, 0.0, 0.0}},
      {"DefaultUp", Gmat::RVECTOR_TYPE, {0.0, 0.0, 1.0}},
      {"FOVy", Gmat::REAL_TYPE},
      {"CurrentEye", Gmat::RVECTOR_TYPE, {0.0, 0.0, 30000.0}},
      {"CurrentCenter", Gmat::RVECTOR_TYPE, {0.0, 0.0, 0.0}},
      {"CurrentUp", Gmat::RVECTOR_TYPE, {0.0, 0.0, 1.0}},
      {"LookAtFrame", Gmat::STRING_TYPE},
      {"ShortestAngle", Gmat::ON_OFF_TYPE},
   };
}

std::vector<OpenFramesField> vector_fields()
{
   return {
      {"VectorColor", Gmat::RVECTOR_TYPE, {255.0, 255.0, 255.0}},
      {"SourceObject", Gmat::STRING_TYPE},
      {"VectorType", Gmat::STRING_TYPE},
      {"DestinationObject", Gmat::STRING_TYPE},
      {"VectorLabel", Gmat::STRING_TYPE},
      {"VectorLengthType", Gmat::STRING_TYPE},
      {"BFStartPoint", Gmat::RVECTOR_TYPE, {0.0, 0.0, 0.0}},
      {"BFDirection", Gmat::RVECTOR_TYPE, {0.0, 0.0, 1.0}},
   };
}

std::vector<OpenFramesField> sensor_mask_fields()
{
   return {
      {"Source", Gmat::STRING_TYPE},
      {"Hardware", Gmat::STRING_TYPE},
      {"Label", Gmat::STRING_TYPE},
      {"LengthType", Gmat::STRING_TYPE},
      {"Length", Gmat::REAL_TYPE},
   };
}

}  // namespace

std::vector<OpenFramesField> OpenFramesResource::FieldsFor(const std::string& typeName)
{
   if (typeName == "OpenFramesView")
      return view_fields();
   if (typeName == "OpenFramesVector")
      return vector_fields();
   if (typeName == "OpenFramesSensorMask")
      return sensor_mask_fields();
   return {};
}

OpenFramesResource::OpenFramesResource(const std::string& typeName, const std::string& name)
   : GmatBase(GmatType::GetTypeId(typeName), typeName, name), values_(FieldsFor(typeName))
{
   // Setting ids start after GmatBase's own ids, so they never collide with them.
   parameterCount = GmatBaseParamCount + static_cast<Integer>(values_.Size());
}

OpenFramesResource::OpenFramesResource(const OpenFramesResource& other)
   : GmatBase(other), values_(other.values_)
{
}

OpenFramesResource::~OpenFramesResource()
{
}

GmatBase* OpenFramesResource::Clone() const
{
   return new OpenFramesResource(*this);
}

void OpenFramesResource::Copy(const GmatBase* orig)
{
   const auto* source = dynamic_cast<const OpenFramesResource*>(orig);
   if (source == nullptr)
      throw GmatBaseException("OpenFrames resource cannot copy from another type");
   values_ = source->values_;
}

bool OpenFramesResource::RenameRefObject(const UnsignedInt, const std::string&,
                                         const std::string&)
{
   return true;
}

bool OpenFramesResource::HasLocalClones()
{
   return false;
}

bool OpenFramesResource::IsField(const Integer id) const
{
   return id >= GmatBaseParamCount && id < parameterCount;
}

Integer OpenFramesResource::FieldIndex(const Integer id) const
{
   if (!IsField(id))
      throw GmatBaseException("OpenFrames resource \"" + GetName() +
                              "\" has no setting with id " + std::to_string(id));
   return id - GmatBaseParamCount;
}

std::string OpenFramesResource::GetParameterText(const Integer id) const
{
   if (!IsField(id))
      return GmatBase::GetParameterText(id);
   return values_.Field(FieldIndex(id)).name;
}

Integer OpenFramesResource::GetParameterID(const std::string& str) const
{
   const int index = values_.Find(str);
   if (index >= 0)
      return GmatBaseParamCount + index;
   return GmatBase::GetParameterID(str);
}

Gmat::ParameterType OpenFramesResource::GetParameterType(const Integer id) const
{
   if (!IsField(id))
      return GmatBase::GetParameterType(id);
   return values_.Field(FieldIndex(id)).type;
}

bool OpenFramesResource::IsParameterReadOnly(const Integer id) const
{
   if (!IsField(id))
      return GmatBase::IsParameterReadOnly(id);
   return false;
}

Real OpenFramesResource::GetRealParameter(const Integer id) const
{
   if (!IsField(id))
      return GmatBase::GetRealParameter(id);
   return values_.GetReal(FieldIndex(id));
}

Real OpenFramesResource::SetRealParameter(const Integer id, const Real value)
{
   if (!IsField(id))
      return GmatBase::SetRealParameter(id, value);
   values_.SetReal(FieldIndex(id), value);
   return value;
}

Real OpenFramesResource::SetRealParameter(const Integer id, const Real value,
                                          const Integer index)
{
   if (!IsField(id))
      return GmatBase::SetRealParameter(id, value, index);
   values_.SetRvectorElement(FieldIndex(id), index, value);
   return value;
}

Real OpenFramesResource::GetRealParameter(const Integer id, const Integer index) const
{
   if (!IsField(id))
      return GmatBase::GetRealParameter(id, index);
   return values_.GetRvectorElement(FieldIndex(id), index);
}

bool OpenFramesResource::IsSquareBracketAllowedInSetting(const Integer id) const
{
   if (!IsField(id))
      return GmatBase::IsSquareBracketAllowedInSetting(id);
   return OpenFramesAllowsBrackets(values_.Field(FieldIndex(id)).type);
}

Integer OpenFramesResource::GetIntegerParameter(const Integer id) const
{
   if (!IsField(id))
      return GmatBase::GetIntegerParameter(id);
   return values_.GetInteger(FieldIndex(id));
}

Integer OpenFramesResource::SetIntegerParameter(const Integer id, const Integer value)
{
   if (!IsField(id))
      return GmatBase::SetIntegerParameter(id, value);
   values_.SetInteger(FieldIndex(id), value);
   return value;
}

std::string OpenFramesResource::GetStringParameter(const Integer id) const
{
   if (!IsField(id))
      return GmatBase::GetStringParameter(id);
   const Integer index = FieldIndex(id);
   if (values_.Field(index).type == Gmat::ON_OFF_TYPE)
      return values_.GetOnOff(index);
   return values_.GetString(index);
}

bool OpenFramesResource::SetStringParameter(const Integer id, const std::string& value)
{
   if (!IsField(id))
      return GmatBase::SetStringParameter(id, value);
   const Integer index = FieldIndex(id);
   if (values_.Field(index).type == Gmat::ON_OFF_TYPE) {
      values_.SetOnOff(index, value);
      return true;
   }
   values_.AssignString(index, value);
   return true;
}

bool OpenFramesResource::SetStringParameter(const Integer id, const char* value)
{
   return SetStringParameter(id, std::string(value));
}

bool OpenFramesResource::SetStringParameter(const Integer id, const std::string& value,
                                            const Integer index)
{
   if (!IsField(id))
      return GmatBase::SetStringParameter(id, value, index);
   values_.SetStringArray(FieldIndex(id), value, index);
   return true;
}

const StringArray& OpenFramesResource::GetStringArrayParameter(const Integer id) const
{
   if (!IsField(id))
      return GmatBase::GetStringArrayParameter(id);
   return values_.GetStringArray(FieldIndex(id));
}

std::string OpenFramesResource::GetOnOffParameter(const Integer id) const
{
   if (!IsField(id))
      return GmatBase::GetOnOffParameter(id);
   return values_.GetOnOff(FieldIndex(id));
}

bool OpenFramesResource::SetOnOffParameter(const Integer id, const std::string& value)
{
   if (!IsField(id))
      return GmatBase::SetOnOffParameter(id, value);
   values_.SetOnOff(FieldIndex(id), value);
   return true;
}

bool OpenFramesResource::GetBooleanParameter(const Integer id) const
{
   if (!IsField(id))
      return GmatBase::GetBooleanParameter(id);
   return values_.GetBoolean(FieldIndex(id));
}

bool OpenFramesResource::SetBooleanParameter(const Integer id, const bool value)
{
   if (!IsField(id))
      return GmatBase::SetBooleanParameter(id, value);
   values_.SetBoolean(FieldIndex(id), value);
   return value;
}

const BooleanArray& OpenFramesResource::GetBooleanArrayParameter(const Integer id) const
{
   if (!IsField(id))
      return GmatBase::GetBooleanArrayParameter(id);
   return values_.GetBooleanArray(FieldIndex(id));
}

bool OpenFramesResource::SetBooleanArrayParameter(const Integer id,
                                                  const BooleanArray& valueArray)
{
   if (!IsField(id))
      return GmatBase::SetBooleanArrayParameter(id, valueArray);
   values_.SetBooleanArray(FieldIndex(id), valueArray);
   return true;
}

const Rvector& OpenFramesResource::GetRvectorParameter(const Integer id) const
{
   if (!IsField(id))
      return GmatBase::GetRvectorParameter(id);
   return values_.GetRvector(FieldIndex(id));
}

const Rvector& OpenFramesResource::SetRvectorParameter(const Integer id, const Rvector& value)
{
   if (!IsField(id))
      return GmatBase::SetRvectorParameter(id, value);
   values_.SetRvector(FieldIndex(id), value);
   return values_.GetRvector(FieldIndex(id));
}
