// Describe mode: lists the engine's creatable resource types, their fields and
// the mission command names. No mission is interpreted or run.

#include <algorithm>
#include <cstddef>
#include <exception>
#include <set>
#include <sstream>
#include <string>
#include <vector>

#include "BaseException.hpp"
#include "GmatBase.hpp"
#include "GmatGlobal.hpp"
#include "Spacecraft.hpp"
#include "TimeSystemConverter.hpp"
#include "gmatdefs.hpp"
#include "host.hpp"
#include "protocol.hpp"
#include "utildefs.hpp"

namespace {

// The same cap as the pre-run check: at most 1,000 entries in each list.
constexpr std::size_t kDescribeLimit = 1000;
// Command names per frame, so every frame stays far below the frame limit.
constexpr std::size_t kCommandsPerFrame = 500;
// Longest default text sent for one field. A longer value is left out, not cut.
constexpr std::size_t kDefaultLimit = 256;
// Most choices sent for one enumerated field, and longest text for one choice. A list
// over either cap, or with an empty choice, is left out, not cut.
constexpr std::size_t kChoiceLimit = 256;
constexpr std::size_t kChoiceBytes = 256;
// Longest unit text sent for one field. A longer unit, or a placeholder, is left out.
constexpr std::size_t kUnitLimit = 32;

struct DescribeTotals {
   std::size_t resource_types = 0;
   std::size_t skipped_types = 0;
};

struct FieldScan {
   std::string json;
   bool truncated = false;
   std::size_t skipped = 0;
};

std::string bool_json(bool value)
{
   return value ? "true" : "false";
}

std::string string_list(const std::vector<std::string>& values)
{
   std::string result = "[";
   for (std::size_t index = 0; index < values.size(); ++index) {
      if (index != 0)
         result += ",";
      result += json_quote(values[index]);
   }
   return result + "]";
}

// Creates a probe object so its fields can be read. Returns nullptr when the
// engine refuses. The probe is not freed: the host exits after this answer,
// and freeing a half-built GMAT object is a fault risk.
GmatBase* create_probe(Moderator* moderator, UnsignedInt type_id,
                       const std::string& type_name, const std::string& probe_name)
{
   try {
      return moderator->CreateObject(type_id, type_name, probe_name);
   } catch (const BaseException&) {
      return nullptr;
   }
}

// Spacecraft names its element fields (SMA, ECC, ... and X, VX, ...) in ids
// above the range that GetParameterCount covers. That range is protected, so a
// derived struct reads it. The struct is never built.
struct SpacecraftRepresentations : Spacecraft {
   static Integer first() { return CART_X; }
   static Integer end() { return EndMultipleReps; }
};

std::vector<Integer> parameter_ids(GmatBase* probe)
{
   std::vector<Integer> ids;
   const Integer parameters = probe->GetParameterCount();
   for (Integer id = 0; id < parameters; ++id)
      ids.push_back(id);
   if (dynamic_cast<Spacecraft*>(probe) != nullptr) {
      for (Integer id = SpacecraftRepresentations::first();
           id < SpacecraftRepresentations::end(); ++id)
         ids.push_back(id);
   }
   return ids;
}

// The default of one field, written as GMAT writes it in a script: numbers at the
// data precision, strings and names without quotes. Returns false when the engine
// gives no such value, so the field is sent without a default.
bool default_text(GmatBase* probe, Integer id, std::string& text)
{
   std::ostringstream out;
   out.precision(GmatGlobal::Instance()->GetDataPrecision());
   switch (probe->GetParameterType(id)) {
   case Gmat::REAL_TYPE:
   case Gmat::TIME_TYPE:
      out << probe->GetRealParameter(id);
      break;
   case Gmat::INTEGER_TYPE:
      out << probe->GetIntegerParameter(id);
      break;
   case Gmat::UNSIGNED_INT_TYPE:
      out << probe->GetUnsignedIntParameter(id);
      break;
   case Gmat::BOOLEAN_TYPE:
      out << (probe->GetBooleanParameter(id) ? "true" : "false");
      break;
   case Gmat::ON_OFF_TYPE:
      out << probe->GetOnOffParameter(id);
      break;
   case Gmat::STRING_TYPE:
   case Gmat::FILENAME_TYPE:
   case Gmat::OBJECT_TYPE:
   case Gmat::ENUMERATION_TYPE:
   case Gmat::COLOR_TYPE:
      out << probe->GetStringParameter(id);
      break;
   default:
      return false;
   }
   text = out.str();
   return !text.empty() && text.size() <= kDefaultLimit;
}

// The ,"default":"..." part for one field, or nothing when the engine gives no default.
// Only settable fields are read: a computed output (for example PowerSystem's
// TotalPowerAvailable) can fault on a fresh object, and it has no value to set.
std::string default_part(GmatBase* probe, Integer id, bool settable)
{
   std::string text;
   try {
      if (settable && default_text(probe, id, text))
         return "," + json_string("default", text);
   } catch (const BaseException&) {
   }
   return "";
}

// True for the epoch format fields. GMAT's panels fill their dropdowns with the time
// representations from TimeSystemConverter, not from GetPropertyEnumStrings.
bool is_epoch_format_field(GmatBase* probe, Integer id)
{
   const std::string name = probe->GetParameterText(id);
   return name == "DateFormat" || name == "EpochFormat" || name == "InputEpochFormat";
}

// The ,"choices":[...] part for one settable field: the list GMAT's panels show. An
// enumeration uses GetPropertyEnumStrings; an epoch format field uses the time
// representations. Returns nothing when the engine gives no list or it is over a cap.
std::string choices_part(GmatBase* probe, Integer id, bool settable)
{
   try {
      if (!settable)
         return "";
      const auto type = probe->GetParameterType(id);
      std::vector<std::string> choices;
      if (type == Gmat::ENUMERATION_TYPE) {
         // Copy the list now: an engine may return a reference to a shared array.
         const StringArray& values = probe->GetPropertyEnumStrings(id);
         choices.assign(values.begin(), values.end());
      }
      if (choices.empty() && (type == Gmat::ENUMERATION_TYPE || type == Gmat::STRING_TYPE) &&
          is_epoch_format_field(probe, id))
         choices = TimeSystemConverter::Instance()->GetValidTimeRepresentations();
      if (choices.empty() || choices.size() > kChoiceLimit)
         return "";
      for (const std::string& choice : choices) {
         if (choice.empty() || choice.size() > kChoiceBytes)
            return "";
      }
      return ",\"choices\":" + string_list(choices);
   } catch (const BaseException&) {
      return "";
   }
}

// Keeps a unit only when it is usable: control characters are dropped, and the rest
// must be non-empty, within the cap and not a placeholder. GMAT writes "?" in a unit
// it has not settled (SolarPowerSystem's coefficients, "kW?") and "TBD" for the same.
bool unit_text(const std::string& raw, std::string& text)
{
   text.clear();
   for (const char character : raw) {
      const auto code = static_cast<unsigned char>(character);
      if (code >= 0x20 && code != 0x7f)
         text += character;
   }
   if (text.empty() || text.size() > kUnitLimit || text == "TBD" ||
       text.find('?') != std::string::npos)
      return false;
   return true;
}

// The ,"unit":"..." part for one field, or nothing when the engine gives no usable unit.
// A call that throws leaves the unit out and does not fail the describe.
std::string unit_part(GmatBase* probe, Integer id)
{
   try {
      std::string text;
      if (unit_text(probe->GetParameterUnit(id), text))
         return "," + json_string("unit", text);
   } catch (const BaseException&) {
   }
   return "";
}

// Reads every parameter. A parameter whose name or type the engine will not
// report is counted as skipped, never invented. A name listed twice is sent once.
FieldScan scan_fields(GmatBase* probe)
{
   FieldScan scan;
   std::string fields;
   std::set<std::string> names;
   std::size_t count = 0;
   for (const Integer id : parameter_ids(probe)) {
      std::string name;
      std::string type;
      try {
         name = probe->GetParameterText(id);
         type = probe->GetParameterTypeString(id);
      } catch (const BaseException&) {
         ++scan.skipped;
         continue;
      }
      // The engine does not answer read-only for some element ids (Spacecraft
      // SMA and similar). Those send null, not a guessed value.
      std::string read_only = "null";
      bool settable = false;
      try {
         const bool locked = probe->IsParameterReadOnly(id);
         read_only = bool_json(locked);
         settable = !locked;
      } catch (const BaseException&) {
      }
      if (name.empty() || type.empty()) {
         ++scan.skipped;
         continue;
      }
      if (!names.insert(name).second)
         continue;
      if (count >= kDescribeLimit) {
         scan.truncated = true;
         break;
      }
      if (count != 0)
         fields += ",";
      fields += "{" + json_string("name", name) + "," + json_string("type", type) +
                ",\"read_only\":" + read_only + default_part(probe, id, settable) +
                choices_part(probe, id, settable) + unit_part(probe, id) + "}";
      ++count;
   }
   scan.json = "[" + fields + "]";
   return scan;
}

// Sends one resource type. Returns false when the channel has closed.
bool send_resource_type(Channel& channel, Moderator* moderator, UnsignedInt type_id,
                        const std::string& name, std::size_t serial, DescribeTotals& totals)
{
   GmatBase* probe = create_probe(moderator, type_id, name,
                                  "DescribeProbe" + std::to_string(serial));
   FieldScan scan;
   if (probe != nullptr) {
      try {
         scan = scan_fields(probe);
      } catch (const BaseException&) {
         probe = nullptr;
      }
   }
   if (probe == nullptr) {
      ++totals.skipped_types;
      return true;
   }
   return channel.send(FrameType::Describe,
                       "{" + json_string("kind", "resource-type") + "," +
                          json_string("name", name) + ",\"fields\":" + scan.json +
                          ",\"fields_truncated\":" + bool_json(scan.truncated) +
                          ",\"skipped_fields\":" + std::to_string(scan.skipped) + "}");
}

// Sends every part of the answer, then the summary. Returns false when the channel has closed.
bool send_describe_parts(Moderator* moderator, Channel& channel)
{
   DescribeTotals totals;
   std::set<std::string> seen;
   bool types_truncated = false;
   // Object types from SPACECRAFT up to UNKNOWN_OBJECT. COMMAND is listed separately.
   for (int raw = Gmat::SPACECRAFT; raw < Gmat::UNKNOWN_OBJECT && !types_truncated; ++raw) {
      if (raw == Gmat::COMMAND)
         continue;
      // Copy the list: GMAT reuses the array it returns.
      const StringArray names = moderator->GetListOfFactoryItems(static_cast<UnsignedInt>(raw));
      for (const std::string& name : names) {
         if (!seen.insert(name).second)
            continue;
         if (totals.resource_types >= kDescribeLimit) {
            types_truncated = true;
            break;
         }
         const std::size_t serial = totals.resource_types++;
         if (!send_resource_type(channel, moderator, static_cast<UnsignedInt>(raw), name,
                                 serial, totals))
            return false;
      }
   }

   const StringArray commands = moderator->GetListOfFactoryItems(Gmat::COMMAND);
   const std::size_t command_count = std::min(commands.size(), kDescribeLimit);
   for (std::size_t start = 0; start < command_count; start += kCommandsPerFrame) {
      const std::size_t stop = std::min(command_count, start + kCommandsPerFrame);
      const std::vector<std::string> block(commands.begin() + start, commands.begin() + stop);
      if (!channel.send(FrameType::Describe,
                        "{\"kind\":\"commands\",\"names\":" + string_list(block) + "}"))
         return false;
   }

   return channel.send(FrameType::Describe,
                       "{" + json_string("kind", "summary") +
                          ",\"resource_types_truncated\":" + bool_json(types_truncated) +
                          ",\"commands_truncated\":" + bool_json(commands.size() > kDescribeLimit) +
                          ",\"skipped_types\":" + std::to_string(totals.skipped_types) + "}");
}

}  // namespace

void EngineHost::describe_mission()
{
   try {
      if (send_describe_parts(moderator_, channel_)) {
         send_end("completed", 1);
         return;
      }
      receiver_.ShowMessage("Describe could not send every part.\n");
   } catch (const BaseException& exception) {
      receiver_.ShowMessage(exception.GetFullMessage() + "\n");
   } catch (const std::exception& exception) {
      receiver_.ShowMessage(std::string("Engine host exception: ") + exception.what() + "\n");
   } catch (...) {
      receiver_.ShowMessage("Engine host caught an unknown exception.\n");
   }
   send_end("run-error", -1);
}
