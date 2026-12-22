#include "openframes_interface.hpp"

#include "GmatBaseException.hpp"

OpenFramesInterface::OpenFramesInterface(const std::string& name)
   : OrbitView(name), extras_(ExtraFields())
{
   typeName = "OpenFramesInterface";
   parameterCount = OrbitViewParamCount + static_cast<Integer>(extras_.Size());
}

OpenFramesInterface::OpenFramesInterface(const OpenFramesInterface& other)
   : OrbitView(other), extras_(other.extras_)
{
}

OpenFramesInterface::~OpenFramesInterface()
{
}

std::vector<OpenFramesField> OpenFramesInterface::ExtraFields()
{
   return {
      {"View", Gmat::STRINGARRAY_TYPE},
      {"Vector", Gmat::STRINGARRAY_TYPE},
      {"SensorMask", Gmat::STRINGARRAY_TYPE},
      {"StarSettings", Gmat::STRING_TYPE},
      {"TimeSyncParent", Gmat::STRING_TYPE},
      {"DrawXYPlane", Gmat::BOOLEANARRAY_TYPE},
      {"DrawLabel", Gmat::BOOLEANARRAY_TYPE},
      {"DrawGrid", Gmat::BOOLEANARRAY_TYPE},
      {"DrawTrajectory", Gmat::BOOLEANARRAY_TYPE},
      {"DrawAxes", Gmat::BOOLEANARRAY_TYPE},
      {"DrawUsePropLabel", Gmat::BOOLEANARRAY_TYPE},
      {"DrawCenterPoint", Gmat::BOOLEANARRAY_TYPE},
      {"DrawEndPoints", Gmat::BOOLEANARRAY_TYPE},
      {"DrawVelocity", Gmat::BOOLEANARRAY_TYPE},
      {"DrawLineWidth", Gmat::RVECTOR_TYPE, {2.0}},
      {"DrawMarkerSize", Gmat::RVECTOR_TYPE, {10.0}},
      {"DrawFontSize", Gmat::RVECTOR_TYPE, {14.0}},
      {"DrawFontPosition", Gmat::STRINGARRAY_TYPE},
      {"AxesLength", Gmat::REAL_TYPE},
      {"AxesLabels", Gmat::ON_OFF_TYPE},
      {"FrameLabel", Gmat::ON_OFF_TYPE},
      {"StarCatalog", Gmat::STRING_TYPE},
      {"MinStarMag", Gmat::REAL_TYPE},
      {"MaxStarMag", Gmat::REAL_TYPE},
      {"MinStarPixels", Gmat::INTEGER_TYPE},
      {"MaxStarPixels", Gmat::INTEGER_TYPE},
      {"MinStarDimRatio", Gmat::REAL_TYPE},
      {"ShowToolbar", Gmat::BOOLEAN_TYPE},
      {"SolverIterLastN", Gmat::INTEGER_TYPE},
      {"ShowVR", Gmat::BOOLEAN_TYPE},
      {"PlaybackTimeScale", Gmat::REAL_TYPE},
      {"MultisampleAntiAliasing", Gmat::ON_OFF_TYPE},
      {"MSAASamples", Gmat::INTEGER_TYPE},
   };
}

bool OpenFramesInterface::IsOrbitViewSetting(const std::string& name)
{
   // The last five are Subscriber settings: GMAT's base class checks and
   // stores them, so they keep GMAT's own meaning here.
   return name == "Add" || name == "CoordinateSystem" || name == "DrawObject" ||
          name == "ShowPlot" || name == "Axes" || name == "XYPlane" ||
          name == "EclipticPlane" || name == "EnableStars" || name == "StarCount" ||
          name == "SolverIterations" || name == "Maximized" || name == "UpperLeft" ||
          name == "Size" || name == "RelativeZOrder";
}

bool OpenFramesInterface::IsExtra(const Integer id) const
{
   return id >= OrbitViewParamCount;
}

Integer OpenFramesInterface::ExtraIndex(const Integer id) const
{
   if (id < OrbitViewParamCount || id >= parameterCount)
      throw GmatBaseException("OpenFramesInterface \"" + GetName() +
                              "\" has no setting with id " + std::to_string(id));
   return id - OrbitViewParamCount;
}

GmatBase* OpenFramesInterface::Clone() const
{
   return new OpenFramesInterface(*this);
}

void OpenFramesInterface::Copy(const GmatBase* orig)
{
   const auto* source = dynamic_cast<const OpenFramesInterface*>(orig);
   if (source == nullptr)
      throw GmatBaseException("OpenFramesInterface cannot copy from another type");
   OrbitView::Copy(orig);
   extras_ = source->extras_;
}

Integer OpenFramesInterface::GetParameterID(const std::string& str) const
{
   const int extra = extras_.Find(str);
   if (extra >= 0)
      return OrbitViewParamCount + extra;
   if (IsOrbitViewSetting(str))
      return OrbitView::GetParameterID(str);
   throw GmatBaseException("The object named \"" + GetName() + "\" of type \"" +
                           GetTypeName() + "\" has no parameter defined with \"" +
                           str + "\"");
}

std::string OpenFramesInterface::GetParameterText(const Integer id) const
{
   if (IsExtra(id))
      return extras_.Field(ExtraIndex(id)).name;
   return OrbitView::GetParameterText(id);
}

Gmat::ParameterType OpenFramesInterface::GetParameterType(const Integer id) const
{
   if (IsExtra(id))
      return extras_.Field(ExtraIndex(id)).type;
   return OrbitView::GetParameterType(id);
}

bool OpenFramesInterface::IsParameterReadOnly(const Integer id) const
{
   if (IsExtra(id))
      return false;
   // Hidden OrbitView settings are read-only, so saving leaves them out.
   if (!IsOrbitViewSetting(OrbitView::GetParameterText(id)))
      return true;
   return OrbitView::IsParameterReadOnly(id);
}

Real OpenFramesInterface::GetRealParameter(const Integer id) const
{
   if (IsExtra(id))
      return extras_.GetReal(ExtraIndex(id));
   return OrbitView::GetRealParameter(id);
}

Real OpenFramesInterface::SetRealParameter(const Integer id, const Real value)
{
   if (IsExtra(id)) {
      extras_.SetReal(ExtraIndex(id), value);
      return value;
   }
   return OrbitView::SetRealParameter(id, value);
}

Real OpenFramesInterface::SetRealParameter(const Integer id, const Real value,
                                           const Integer index)
{
   if (IsExtra(id)) {
      extras_.SetRvectorElement(ExtraIndex(id), index, value);
      return value;
   }
   return OrbitView::SetRealParameter(id, value, index);
}

Real OpenFramesInterface::GetRealParameter(const Integer id, const Integer index) const
{
   if (IsExtra(id))
      return extras_.GetRvectorElement(ExtraIndex(id), index);
   return OrbitView::GetRealParameter(id, index);
}

bool OpenFramesInterface::IsSquareBracketAllowedInSetting(const Integer id) const
{
   if (IsExtra(id))
      return OpenFramesAllowsBrackets(extras_.Field(ExtraIndex(id)).type);
   return OrbitView::IsSquareBracketAllowedInSetting(id);
}

Integer OpenFramesInterface::GetIntegerParameter(const Integer id) const
{
   if (IsExtra(id))
      return extras_.GetInteger(ExtraIndex(id));
   return OrbitView::GetIntegerParameter(id);
}

Integer OpenFramesInterface::SetIntegerParameter(const Integer id, const Integer value)
{
   if (IsExtra(id)) {
      extras_.SetInteger(ExtraIndex(id), value);
      return value;
   }
   return OrbitView::SetIntegerParameter(id, value);
}

std::string OpenFramesInterface::GetStringParameter(const Integer id) const
{
   if (IsExtra(id))
      return extras_.GetString(ExtraIndex(id));
   return OrbitView::GetStringParameter(id);
}

bool OpenFramesInterface::SetStringParameter(const Integer id, const std::string& value)
{
   if (IsExtra(id)) {
      extras_.AssignString(ExtraIndex(id), value);
      return true;
   }
   return OrbitView::SetStringParameter(id, value);
}

std::string OpenFramesInterface::GetOnOffParameter(const Integer id) const
{
   if (IsExtra(id))
      return extras_.GetOnOff(ExtraIndex(id));
   return OrbitView::GetOnOffParameter(id);
}

bool OpenFramesInterface::SetOnOffParameter(const Integer id, const std::string& value)
{
   if (IsExtra(id)) {
      extras_.SetOnOff(ExtraIndex(id), value);
      return true;
   }
   return OrbitView::SetOnOffParameter(id, value);
}

bool OpenFramesInterface::SetStringParameter(const Integer id, const char* value)
{
   return SetStringParameter(id, std::string(value));
}

bool OpenFramesInterface::SetStringParameter(const Integer id, const std::string& value,
                                             const Integer index)
{
   if (IsExtra(id)) {
      extras_.SetStringArray(ExtraIndex(id), value, index);
      return true;
   }
   return OrbitView::SetStringParameter(id, value, index);
}

const StringArray& OpenFramesInterface::GetStringArrayParameter(const Integer id) const
{
   if (IsExtra(id))
      return extras_.GetStringArray(ExtraIndex(id));
   return OrbitView::GetStringArrayParameter(id);
}

bool OpenFramesInterface::GetBooleanParameter(const Integer id) const
{
   if (IsExtra(id))
      return extras_.GetBoolean(ExtraIndex(id));
   return OrbitView::GetBooleanParameter(id);
}

bool OpenFramesInterface::SetBooleanParameter(const Integer id, const bool value)
{
   if (IsExtra(id)) {
      extras_.SetBoolean(ExtraIndex(id), value);
      return value;
   }
   return OrbitView::SetBooleanParameter(id, value);
}

const BooleanArray& OpenFramesInterface::GetBooleanArrayParameter(const Integer id) const
{
   if (IsExtra(id))
      return extras_.GetBooleanArray(ExtraIndex(id));
   return OrbitView::GetBooleanArrayParameter(id);
}

bool OpenFramesInterface::SetBooleanArrayParameter(const Integer id,
                                                   const BooleanArray& valueArray)
{
   if (IsExtra(id)) {
      extras_.SetBooleanArray(ExtraIndex(id), valueArray);
      return true;
   }
   return OrbitView::SetBooleanArrayParameter(id, valueArray);
}

const Rvector& OpenFramesInterface::GetRvectorParameter(const Integer id) const
{
   if (IsExtra(id))
      return extras_.GetRvector(ExtraIndex(id));
   return OrbitView::GetRvectorParameter(id);
}

const Rvector& OpenFramesInterface::SetRvectorParameter(const Integer id, const Rvector& value)
{
   if (IsExtra(id)) {
      extras_.SetRvector(ExtraIndex(id), value);
      return extras_.GetRvector(ExtraIndex(id));
   }
   return OrbitView::SetRvectorParameter(id, value);
}
