#include "check_objects.hpp"

#include "FileManager.hpp"
#include "GmatBase.hpp"
#include "ReportFile.hpp"
#include "check_util.hpp"
#include <cstddef>
#include <set>

namespace {
// Script names of String parameters that GMAT uses as file names. They are
// String typed, so the file-type test alone would hide them.
bool is_file_string(const std::string& name)
{
   static const std::set<std::string> names = {
      "DEFilename", "SPKFilename", "LSKFilename", "PCKFilename", "EopFileName",
      "CSSISpaceWeatherFile", "SchattenFile", "InputFile"};
   return names.count(name) != 0;
}

// DragForce never reports its weather files as default. Its constructor sets
// them from the startup file, so that value is the default here.
bool is_startup_weather_default(GmatBase* object, const std::string& name,
                                const std::string& path)
{
   if (object->GetTypeName() != "DragForce")
      return false;
   try {
      if (name == "CSSISpaceWeatherFile")
         return path == FileManager::Instance()->GetFilename("CSSI_FLUX_FILE");
      if (name == "SchattenFile")
         return path == FileManager::Instance()->GetFilename("SCHATTEN_FILE");
   } catch (const BaseException&) {
   }
   return false;
}

bool has_parameter(GmatBase* object, const std::string& name)
{
   try {
      return object->GetParameterID(name) >= 0;
   } catch (const BaseException&) {
      return false;
   }
}

void collect(GmatBase* object, std::vector<CheckFileField>& fields,
             std::set<GmatBase*>& visited, std::size_t depth)
{
   if (object == nullptr || !visited.insert(object).second) return;
   if (depth > kCheckMaxDepth) {
      fields.push_back({object->GetName() + ".owned", {}, true, false, false, false,
                        object});
      return;
   }
   const std::string type = object->GetTypeName();
   const bool output_type = type == "ReportFile" || type == "EphemerisFile" ||
                            object->IsOfType("EventLocator");
   const bool python_type = type == "ExternalModel" || type == "ExternalForceModel";
   if (python_type)
      fields.push_back({object->GetName() + ".External", {}, false, true, true, false,
                        object});
   for (Integer id = 0; id < object->GetParameterCount(); ++id) {
      std::string name;
      try {
         name = object->GetParameterText(id);
         const Gmat::ParameterType type = object->GetParameterType(id);
         const bool file_field = type == Gmat::FILENAME_TYPE ||
                                 name == "FullPathFileName" ||
                                 (type == Gmat::STRING_TYPE && is_file_string(name));
         if (!file_field)
            continue;
      } catch (const BaseException&) {
         continue;
      }
      // A solver's ReportFile is a file the solver writes.
      const bool written = output_type || name == "ReportFile";
      try {
         // The full path is listed through PotentialFile, so skip this copy.
         if (name == "PotentialFileFullPath")
            continue;
         if (!output_type && object->IsParameterEqualToDefault(id))
            continue;
         std::string path = object->GetStringParameter(id);
         if (name == "PotentialFile" && has_parameter(object, "PotentialFileFullPath")) {
            // GMAT searches the script folder, then the startup data folder. Report
            // the file that search found. An empty result stays unknown.
            path = object_parameter(object, "PotentialFileFullPath");
            if (path.empty()) {
               fields.push_back({object->GetName() + "." + name, {}, false, python_type,
                                 false, false, object});
               continue;
            }
         }
         if (name == "ModelFile" && path == "aura.3ds")
            continue;
         if (!output_type && is_startup_weather_default(object, name, path))
            continue;
         if (!output_type && path.empty())
            continue;
         // Filename of the same report is already listed, so this copy is skipped.
         if (output_type && name == "FullPathFileName")
            continue;
         if (auto* report = dynamic_cast<ReportFile*>(object)) {
            if (name == "Filename")
               path = report->GetFullPathFileName();
         }
         fields.push_back({object->GetName() + "." + name, path, written, python_type,
                           false, false, object});
      } catch (const BaseException&) {
         fields.push_back({object->GetName() + "." + name, {}, written, python_type,
                           false, true, object});
      }
   }
   if (output_type && fields.empty())
      fields.push_back({object->GetName() + ".Filename", {}, true, false, false, false,
                        object});
   for (Integer index = 0; index < object->GetOwnedObjectCount(); ++index)
      collect(object->GetOwnedObject(index), fields, visited, depth + 1);
}
}

std::vector<CheckFileField> inspect_file_fields(GmatBase* object, std::size_t depth)
{
   std::vector<CheckFileField> fields;
   std::set<GmatBase*> visited;
   collect(object, fields, visited, depth);
   return fields;
}
