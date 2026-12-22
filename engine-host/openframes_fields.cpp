#include "openframes_fields.hpp"

#include <utility>

#include "GmatBaseException.hpp"

namespace {

const char* kind_name(Gmat::ParameterType type)
{
   switch (type) {
   case Gmat::BOOLEAN_TYPE: return "Boolean";
   case Gmat::ON_OFF_TYPE: return "On/Off";
   case Gmat::INTEGER_TYPE: return "Integer";
   case Gmat::REAL_TYPE: return "Real";
   case Gmat::STRING_TYPE: return "String";
   case Gmat::RVECTOR_TYPE: return "Rvector";
   case Gmat::STRINGARRAY_TYPE: return "String list";
   case Gmat::BOOLEANARRAY_TYPE: return "Boolean list";
   default: return "other";
   }
}

}  // namespace

std::string OpenFramesOnOff(bool value)
{
   return value ? "On" : "Off";
}

bool OpenFramesAllowsBrackets(Gmat::ParameterType type)
{
   return type == Gmat::RVECTOR_TYPE || type == Gmat::BOOLEANARRAY_TYPE;
}

OpenFramesFieldValues::OpenFramesFieldValues(std::vector<OpenFramesField> fields)
   : fields_(std::move(fields)), slots_(fields_.size())
{
   // Start values: an empty vector or boolean list would be saved as [ ],
   // which the parser cannot read back, so each starts with one value.
   for (std::size_t index = 0; index < fields_.size(); ++index) {
      if (fields_[index].type == Gmat::RVECTOR_TYPE)
         StoreReals(static_cast<int>(index), fields_[index].defaults);
      else if (fields_[index].type == Gmat::BOOLEANARRAY_TYPE)
         slots_[index].flags = BooleanArray(1, false);
   }
}

std::size_t OpenFramesFieldValues::Size() const
{
   return fields_.size();
}

int OpenFramesFieldValues::Find(const std::string& name) const
{
   for (std::size_t index = 0; index < fields_.size(); ++index)
      if (fields_[index].name == name)
         return static_cast<int>(index);
   return -1;
}

void OpenFramesFieldValues::CheckIndex(int index) const
{
   if (index < 0 || static_cast<std::size_t>(index) >= fields_.size())
      throw GmatBaseException("setting index " + std::to_string(index) +
                              " is out of range");
}

const OpenFramesField& OpenFramesFieldValues::Field(int index) const
{
   CheckIndex(index);
   return fields_[static_cast<std::size_t>(index)];
}

void OpenFramesFieldValues::RequireKind(int index, Gmat::ParameterType expected,
                                        const char* accessor) const
{
   const OpenFramesField& field = Field(index);
   if (field.type != expected)
      throw GmatBaseException("\"" + field.name + "\" does not take a " +
                              kind_name(expected) + " value (" + accessor + ")");
}

bool OpenFramesFieldValues::GetBoolean(int index) const
{
   RequireKind(index, Gmat::BOOLEAN_TYPE, "GetBoolean");
   return slots_[index].boolean;
}

void OpenFramesFieldValues::SetBoolean(int index, bool value)
{
   RequireKind(index, Gmat::BOOLEAN_TYPE, "SetBoolean");
   slots_[index].boolean = value;
}

std::string OpenFramesFieldValues::GetOnOff(int index) const
{
   RequireKind(index, Gmat::ON_OFF_TYPE, "GetOnOff");
   return slots_[index].text;
}

void OpenFramesFieldValues::SetOnOff(int index, const std::string& value)
{
   RequireKind(index, Gmat::ON_OFF_TYPE, "SetOnOff");
   if (value != "On" && value != "Off")
      throw GmatBaseException("\"" + value + "\" is not a valid value for \"" +
                              fields_[index].name + "\"; use On or Off");
   slots_[index].text = value;
}

Integer OpenFramesFieldValues::GetInteger(int index) const
{
   RequireKind(index, Gmat::INTEGER_TYPE, "GetInteger");
   return slots_[index].integer;
}

void OpenFramesFieldValues::SetInteger(int index, Integer value)
{
   RequireKind(index, Gmat::INTEGER_TYPE, "SetInteger");
   slots_[index].integer = value;
}

Real OpenFramesFieldValues::GetReal(int index) const
{
   RequireKind(index, Gmat::REAL_TYPE, "GetReal");
   return slots_[index].real;
}

void OpenFramesFieldValues::SetReal(int index, Real value)
{
   RequireKind(index, Gmat::REAL_TYPE, "SetReal");
   slots_[index].real = value;
}

std::string OpenFramesFieldValues::GetString(int index) const
{
   RequireKind(index, Gmat::STRING_TYPE, "GetString");
   return slots_[index].text;
}

void OpenFramesFieldValues::SetString(int index, const std::string& value)
{
   RequireKind(index, Gmat::STRING_TYPE, "SetString");
   slots_[index].text = value;
}

const Rvector& OpenFramesFieldValues::GetRvector(int index) const
{
   // A sized empty vector: GMAT's writer fails on an unsized one.
   static const Rvector empty(RealArray(0));
   RequireKind(index, Gmat::RVECTOR_TYPE, "GetRvector");
   const auto& vector = slots_[index].vector;
   return vector ? *vector : empty;
}

void OpenFramesFieldValues::SetRvector(int index, const Rvector& value)
{
   RequireKind(index, Gmat::RVECTOR_TYPE, "SetRvector");
   RealArray items;
   for (Integer element = 0; element < value.GetSize(); ++element)
      items.push_back(value[element]);
   StoreReals(index, items);
}

Real OpenFramesFieldValues::GetRvectorElement(int index, Integer element) const
{
   RequireKind(index, Gmat::RVECTOR_TYPE, "GetRvectorElement");
   const RealArray& items = slots_[index].reals;
   if (element < 0 || static_cast<std::size_t>(element) >= items.size())
      throw GmatBaseException("element " + std::to_string(element) +
                              " is out of range for \"" + fields_[index].name + "\"");
   return items[static_cast<std::size_t>(element)];
}

void OpenFramesFieldValues::SetRvectorElement(int index, Integer element, Real value)
{
   RequireKind(index, Gmat::RVECTOR_TYPE, "SetRvectorElement");
   if (element < 0)
      throw GmatBaseException("element " + std::to_string(element) +
                              " is out of range for \"" + fields_[index].name + "\"");
   // GMAT writes a whole [ ... ] list one index at a time, from element 0 up.
   // Element 0 therefore starts a new value, so a shorter list replaces a
   // longer one. GMAT's script syntax has no single-element write for an
   // object property, so no other call reaches this path.
   RealArray items = element == 0 ? RealArray() : slots_[index].reals;
   if (static_cast<std::size_t>(element) >= items.size())
      items.resize(static_cast<std::size_t>(element) + 1, 0.0);
   items[static_cast<std::size_t>(element)] = value;
   StoreReals(index, items);
}

void OpenFramesFieldValues::StoreReals(int index, const RealArray& items)
{
   Slot& slot = slots_[index];
   slot.reals = items;
   slot.vector = std::make_shared<const Rvector>(items);
}

const StringArray& OpenFramesFieldValues::GetStringArray(int index) const
{
   RequireKind(index, Gmat::STRINGARRAY_TYPE, "GetStringArray");
   return slots_[index].strings;
}

void OpenFramesFieldValues::SetStringArray(int index, const std::string& value,
                                           Integer element)
{
   RequireKind(index, Gmat::STRINGARRAY_TYPE, "SetStringArray");
   StringArray& list = slots_[index].strings;
   if (element < 0 || static_cast<std::size_t>(element) == list.size()) {
      list.push_back(value);
      return;
   }
   if (static_cast<std::size_t>(element) > list.size())
      throw GmatBaseException("list element " + std::to_string(element) +
                              " is out of range for \"" + fields_[index].name + "\"");
   list[static_cast<std::size_t>(element)] = value;
}

void OpenFramesFieldValues::AssignString(int index, const std::string& value)
{
   CheckIndex(index);
   // The script sets a string list with a plain assignment that comes with no
   // index. Like stock OrbitView.Add, each such value is appended.
   if (fields_[index].type == Gmat::STRINGARRAY_TYPE) {
      slots_[index].strings.push_back(value);
      return;
   }
   SetString(index, value);
}

const BooleanArray& OpenFramesFieldValues::GetBooleanArray(int index) const
{
   RequireKind(index, Gmat::BOOLEANARRAY_TYPE, "GetBooleanArray");
   return slots_[index].flags;
}

void OpenFramesFieldValues::SetBooleanArray(int index, const BooleanArray& value)
{
   RequireKind(index, Gmat::BOOLEANARRAY_TYPE, "SetBooleanArray");
   slots_[index].flags = value;
}
