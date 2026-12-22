// Describe mode: lists the engine's creatable resource types, their fields and
// the mission command names. No mission is interpreted or run.

#include <algorithm>
#include <cstddef>
#include <exception>
#include <set>
#include <string>
#include <vector>

#include "BaseException.hpp"
#include "GmatBase.hpp"
#include "Spacecraft.hpp"
#include "gmatdefs.hpp"
#include "host.hpp"
#include "protocol.hpp"
#include "utildefs.hpp"

namespace {

// The same cap as the pre-run check: at most 1,000 entries in each list.
constexpr std::size_t kDescribeLimit = 1000;
// Command names per frame, so every frame stays far below the frame limit.
constexpr std::size_t kCommandsPerFrame = 500;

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
      try {
         read_only = bool_json(probe->IsParameterReadOnly(id));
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
                ",\"read_only\":" + read_only + "}";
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
