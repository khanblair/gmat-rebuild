#include "check.hpp"
#include <filesystem>
#include <fstream>
#include <map>
#include <regex>
#include <set>
#include <sstream>
#include <vector>
#include "GmatBase.hpp"
#include "GmatCommand.hpp"
#include "Moderator.hpp"
#include "StringVar.hpp"
#include "UserDefinedFunction.hpp"
#include "check_objects.hpp"
#include "check_util.hpp"
#include "protocol.hpp"
namespace {
constexpr std::uintmax_t kMaxSourceBytes = 1024 * 1024;
struct CheckReport {
   std::vector<std::string> python_calls;
   std::vector<std::string> matlab_calls;
   std::vector<std::string> outputs;
   std::vector<std::string> files;
   std::vector<std::string> risks;
   std::vector<std::string> unknown;
   std::set<std::string> seen_python;
   std::set<std::string> seen_matlab;
   std::set<std::string> seen_outputs;
   std::set<std::string> seen_files;
   std::set<std::string> seen_risks;
   std::set<std::string> seen_unknown;
   bool python_truncated = false, matlab_truncated = false;
   bool outputs_truncated = false, files_truncated = false;
   bool risks_truncated = false, unknown_truncated = false;
};
class Inspector {
public:
   Inspector(Moderator* moderator, const std::string& script_path,
             const std::string& output_directory, const std::string& engine_directory)
      : moderator_(moderator),
        script_path_(std::filesystem::path(script_path).lexically_normal()),
        output_directory_(std::filesystem::path(output_directory).lexically_normal()),
        engine_directory_(engine_directory.empty()
                             ? std::string()
                             : absolute_path(engine_directory, script_path_.parent_path()))
   {
   }

   std::string run()
   {
      scan_source(script_path_, "mission", script_path_);
      inspect_commands(moderator_->GetFirstCommand(), script_path_.string(), {}, 0);
      const ObjectMap* objects = moderator_->GetConfiguredObjectMap();
      if (objects != nullptr)
         inspect_objects(*objects, script_path_.string(), {}, 0);
      if (auto* solar = moderator_->GetSolarSystemInUse()) inspect_objects(
         ObjectMap{{"SolarSystem", solar}}, script_path_.string(), {}, 0);
      // Decide the refused reads only now, when every source has been scanned.
      for (const auto& pending : pending_unexposed_)
         if (!scripts_complete_ || script_words_.count(pending.parameter) != 0)
            add_unknown("input", "file path was not exposed", pending.where);
      return json();
   }

private:
   void add_file(const std::string& kind, const std::filesystem::path& path,
                 const std::string& where)
   {
      if (kind == "mission")
         return;
      const std::string resolved = absolute_path(path.string(), path.parent_path());
      if (resolved.empty()) {
         add_unknown("file", "could not resolve symbolic links", where);
         return;
      }
      add(report_.files, report_.seen_files, report_.files_truncated,
          file_entry(kind, resolved, where, inside_engine(resolved, engine_directory_)));
   }

   void add_unknown(const std::string& kind, const std::string& reason,
                    const std::string& where)
   {
      add(report_.unknown, report_.seen_unknown, report_.unknown_truncated,
          "{" + json_string("kind", kind) + "," + json_string("reason", reason) +
             "," + json_string("where", where) + "}");
   }

   void add_python(const std::string& name, const std::string& where)
   {
      add(report_.python_calls, report_.seen_python, report_.python_truncated,
          entry("python", name.empty() ? "unknown" : name, where));
      add(report_.risks, report_.seen_risks, report_.risks_truncated,
          entry("external-call", "Python", where));
      if (name.empty())
         add_unknown("python-call", "the function name was not exposed", where);
   }

   void add_matlab(const std::string& name, const std::string& where)
   {
      add(report_.matlab_calls, report_.seen_matlab, report_.matlab_truncated,
          entry("matlab", name.empty() ? "unknown" : name, where));
      add(report_.risks, report_.seen_risks, report_.risks_truncated,
          entry("external-call", "MATLAB", where));
      if (name.empty())
         add_unknown("matlab-call", "the function name was not exposed", where);
   }

   void add_output(const std::string& field, const std::string& command,
                   const std::string& path, const std::string& where)
   {
      if (path.empty()) {
         add_unknown("output", "the output path was not exposed", where);
         return;
      }
      const std::string resolved = absolute_path(path, output_directory_);
      if (resolved.empty()) {
         add_unknown("output", "could not resolve symbolic links", where);
         return;
      }
      const std::string key = field + "\n" + resolved;
      if (!report_.seen_outputs.insert(key).second)
         return;
      if (report_.outputs.size() >= kCheckEntryLimit) {
         report_.outputs_truncated = true;
         return;
      }
      report_.outputs.push_back(output_entry(field, command, resolved, where,
         inside_engine(resolved, engine_directory_)));
   }

   static std::string call_name(const std::string& line)
   {
      const std::regex quoted("['\"]([^'\"]+)['\"]");
      std::sregex_iterator it(line.begin(), line.end(), quoted);
      std::sregex_iterator end;
      std::string name;
      for (; it != end; ++it)
         name = (*it)[1].str();
      if (!name.empty())
         return name;
      const auto open = line.find('(');
      const auto close = line.find(')', open == std::string::npos ? 0 : open);
      if (open != std::string::npos && close != std::string::npos)
         return line.substr(open + 1, close - open - 1);
      return {};
   }

   void scan_source(const std::filesystem::path& path, const std::string& kind,
                    const std::filesystem::path& found_in)
   {
      const std::string normalized = path.lexically_normal().string();
      if (scanned_files_.size() >= kCheckEntryLimit) {
         add_unknown("file", "source file count limit reached", normalized);
         scripts_complete_ = false;
         return;
      }
      if (!scanned_files_.insert(normalized).second)
         return;
      add_file(kind, path, found_in.string());

      std::error_code error;
      if (!std::filesystem::is_regular_file(path, error) || error ||
          std::filesystem::file_size(path, error) > kMaxSourceBytes || error) {
         add_unknown("file", "not a regular file or source exceeds 1 MiB", normalized);
         scripts_complete_ = false;
         return;
      }

      std::ifstream input(path);
      if (!input) {
         add_unknown("file", "could not inspect " + kind + " file", path.string());
         scripts_complete_ = false;
         return;
      }
      static const std::regex word_regex("[A-Za-z_][A-Za-z0-9_]*");

      // Same pattern as the guard in check_host.cpp, so every include it reads is listed here.
      const std::regex include_regex(
         "#[Ii]nclude[[:space:]]+['\"]([^'\"]+)['\"]");
      // Same pattern as check_host.cpp, so every line that the guard reads is listed here.
      const std::regex function_path_regex(
         "FunctionPath[[:space:]]*=[[:space:]]*['\"]([^'\"]+)['\"]");
      const std::regex python_regex("CallPythonFunction", std::regex_constants::icase);
      const std::regex python_direct_regex(
         "Python[.]([A-Za-z_][A-Za-z0-9_]*)[.]([A-Za-z_][A-Za-z0-9_]*)[[:space:]]*[(]");
      const std::regex python_create_regex(
         "^[[:space:]]*Create[[:space:]]+PythonFunction[[:space:]]+(.+?);?[[:space:]]*$",
         std::regex_constants::icase);
      const std::regex python_function_regex(
         "^[[:space:]]*([A-Za-z_][A-Za-z0-9_]*)[.]PythonFunction[[:space:]]*=[[:space:]]*['\"]([^'\"]+)['\"]",
         std::regex_constants::icase);
      const std::regex matlab_regex("CallMatlabFunction", std::regex_constants::icase);
      const std::regex filename_regex(
         "^[[:space:]]*([A-Za-z_][A-Za-z0-9_]*)[.]Filename[[:space:]]*=[[:space:]]*['\"]([^'\"]+)['\"]",
         std::regex_constants::icase);
      const std::regex matlab_create_regex(
         "^[[:space:]]*Create[[:space:]]+MatlabFunction[[:space:]]+(.+?);?[[:space:]]*$",
         std::regex_constants::icase);

      std::set<std::string> matlab_names;
      std::map<std::string, std::string> python_names;
      std::set<std::string> output_names;
      const std::regex output_create_regex(
         "^[[:space:]]*Create[[:space:]]+(ReportFile|EphemerisFile)[[:space:]]+([A-Za-z_][A-Za-z0-9_]*)",
         std::regex_constants::icase);
      std::string line;
      std::size_t line_number = 0;
      while (std::getline(input, line)) {
         ++line_number;
         const std::string where = source_location(path, line_number);
         for (std::sregex_iterator word(line.begin(), line.end(), word_regex), end;
              word != end; ++word)
            script_words_.insert(word->str());
         std::smatch match;
         if (std::regex_search(line, match, include_regex)) {
            const std::filesystem::path included =
               absolute_path(match[1].str(), path.parent_path());
            scan_source(included, "include", path);
         }
         const std::regex include_variable_regex(
            "^[[:space:]]*#[Ii]nclude[[:space:]]+([A-Za-z_][A-Za-z0-9_]*)");
         if (std::regex_search(line, match, include_variable_regex)) {
            const ObjectMap* objects = moderator_->GetConfiguredObjectMap();
            auto it = objects == nullptr ? ObjectMap::const_iterator{} : objects->find(match[1].str());
            if (objects != nullptr && it != objects->end()) {
               auto* variable = dynamic_cast<StringVar*>(it->second);
               if (variable != nullptr) {
                  const std::string value = variable->EvaluateString();
                  if (!value.empty())
                     scan_source(absolute_path(value, path.parent_path()), "include", path);
                  else
                     add_unknown("include", "String path is empty", where);
               } else
                  add_unknown("include", "include variable is not a String", where);
            } else
               add_unknown("include", "String path was not exposed", where);
         }
         if (std::regex_search(line, match, function_path_regex)) {
            const std::filesystem::path function_path =
               absolute_path(match[1].str(), path.parent_path());
            scan_source(function_path, "gmat-function", path);
         }
         if (std::regex_search(line, python_regex))
            add_python(call_name(line), where);
         for (std::sregex_iterator it(line.begin(), line.end(), python_direct_regex), end;
              it != end; ++it)
            add_python((*it)[1].str() + "." + (*it)[2].str(), where);
         if (std::regex_search(line, match, python_create_regex)) {
            std::istringstream names(match[1].str());
            std::string name;
            while (names >> name) {
               if (!name.empty() && name.back() == ';')
                  name.pop_back();
               python_names.emplace(name, name);
            }
         }
         if (std::regex_search(line, match, python_function_regex))
            python_names[match[1].str()] = match[2].str();
         if (std::regex_search(line, matlab_regex))
            add_matlab(call_name(line), where);
         if (std::regex_search(line, match, matlab_create_regex)) {
            std::istringstream names(match[1].str());
            std::string name;
            while (names >> name) {
               if (!name.empty() && name.back() == ';')
                  name.pop_back();
               matlab_names.insert(name);
            }
         }
         if (std::regex_search(line, match, output_create_regex))
            output_names.insert(match[2].str());
         if (std::regex_search(line, match, filename_regex)) {
            if (output_names.count(match[1].str()) != 0)
               add_output(match[1].str() + ".Filename", "field",
                          absolute_path(match[2].str(), output_directory_), where);
         }
         for (const std::string& name : matlab_names) {
            const std::regex call_regex("(^|[^A-Za-z0-9_])" + name +
                                        "[[:space:]]*[(]");
            if (std::regex_search(line, call_regex) &&
                line.find("Create MatlabFunction") == std::string::npos)
               add_matlab(name, where);
         }
         for (const auto& python : python_names) {
            const std::regex call_regex("(^|[^A-Za-z0-9_])" + python.first +
                                        "[[:space:]]*[(]");
            if (std::regex_search(line, call_regex) &&
                line.find("Create PythonFunction") == std::string::npos &&
                line.find(".PythonFunction") == std::string::npos)
               add_python(python.second, where);
         }
      }
   }

   void inspect_commands(GmatCommand* start, const std::string& where,
                         std::set<const GmatCommand*> visited, std::size_t depth)
   {
      if (depth > kCheckMaxDepth) {
         add_unknown("command", "nesting exceeds " + std::to_string(kCheckMaxDepth), where);
         return;
      }
      for (GmatCommand* command = start; command != nullptr;
           command = command->GmatCommand::GetNext()) {
         if (!visited.insert(command).second)
            break;
         const std::string type = command->GetTypeName();
         const std::string command_where = where + " (" + type + ")";
         if (type == "CallPythonFunction") {
            const std::string module = object_parameter(command, "PythonModule");
            const std::string name = object_parameter(command, "PythonFunction");
            add_python(module.empty() ? name : module + "." + name, command_where);
         } else if (type == "CallMatlabFunction") {
            add_matlab(object_parameter(command, "FunctionName"), command_where);
         } else if (type == "CallGmatFunction" || type == "CallFunction") {
            const std::string name = object_parameter(command, "FunctionName");
            auto* function = moderator_->GetFunction(name);
            if (function == nullptr)
               add_unknown("function-call", "function is not exposed", command_where);
            else if (auto* user = dynamic_cast<UserDefinedFunction*>(function)) {
               const std::string path = user->GetFunctionPathAndName();
               if (path.empty())
                  add_unknown("function-call", "function path is empty", command_where);
               else
                  scan_source(path, "gmat-function", script_path_);
               inspect_commands(user->GetFunctionControlSequence(), path, visited, depth + 1);
               if (auto* objects = user->GetFunctionObjectMap())
                  inspect_objects(*objects, path, {}, depth + 1);
            }
         } else if (type == "SaveMission" || type == "Save") {
            std::string name = object_parameter(command, "Filename");
            if (name.empty())
               add_unknown("output", "Save filename is unavailable", command_where);
            else {
               if (std::filesystem::path(name).extension().empty()) name += ".script";
               add_output("Filename", type, name, command_where);
            }
         } else if (type == "Report") {
            const std::string name = object_parameter(command, "ReportFile");
            if (name.empty())
               add_unknown("output", "ReportFile reference is unavailable", command_where);
         } else if (type == "Write") {
            if (!object_parameter(command, "ReportFile").empty())
               add_unknown("output", "Write can target a ReportFile", command_where);
         } else if (type == "FindEvents") {
            // The referenced EventLocator is inspected with configured objects.
         } else if (type == "BeginMissionSequence" || type == "NoOp" ||
                    type == "Propagate" || type == "Maneuver" || type == "Stop" ||
                    type == "For" || type == "EndFor" ||
                    type == "While" || type == "EndWhile" || type == "If" ||
                    type == "Else" || type == "EndIf" || type == "Target" ||
                    type == "EndTarget" || type == "Vary" || type == "Achieve" ||
                    type == "Optimize" || type == "EndOptimize" || type == "Minimize" ||
                    type == "NonlinearConstraint" || type == "Toggle" || type == "Create" ||
                    type == "BeginFunction" || type == "EndFunction" || type == "BeginScript" ||
                    type == "EndScript" || type == "BeginFiniteBurn" ||
                    type == "EndFiniteBurn" || type == "PenDown" || type == "PenUp") {
            // These commands have no direct external call or file target.
         } else {
            add_unknown("command", "command effects have not been classified", command_where);
         }
         for (Integer child = 0;; ++child) {
            GmatCommand* child_command = command->GetChildCommand(child);
            if (child_command == nullptr)
               break;
            inspect_commands(child_command, command_where, visited, depth + 1);
         }
      }
   }

   void inspect_objects(const ObjectMap& objects, const std::string& where,
                        std::set<const GmatBase*> visited, std::size_t depth)
   {
      if (depth > kCheckMaxDepth) {
         add_unknown("object", "nesting exceeds " + std::to_string(kCheckMaxDepth), where);
         return;
      }
      for (const auto& item : objects) {
         GmatBase* object = item.second;
         if (object == nullptr || !visited.insert(object).second)
            continue;
         const std::string object_where = where + " (" + object->GetName() + ")";
         for (const auto& field : inspect_file_fields(object, depth)) {
            if (field.external_python) {
               add_python(object_parameter(object, "DerivativesFunction"), object_where);
               add_unknown("plugin", "ExternalForceModel requires Python plugin", object_where);
            }
            if (field.marker)
               continue;
            if (field.unexposed && !field.output) {
               pending_unexposed_.push_back(
                  {field.field.substr(field.field.rfind('.') + 1), object_where});
               continue;
            }
            if (field.output)
               add_output(field.field, object->GetTypeName(), field.path, object_where);
            else if (field.path.empty()) add_unknown("input", "file path was not exposed", field.field);
            else if (!field.path.empty()) {
               const std::string resolved = absolute_path(field.path, script_path_.parent_path());
               if (resolved.empty())
                  add_unknown("input", "could not resolve file path", object_where);
               else if (!inside_engine(resolved, engine_directory_))
                  add_file("input", resolved, field.field);
            }
         }
         if (auto* function = dynamic_cast<UserDefinedFunction*>(object)) {
            const std::string path = function->GetFunctionPathAndName();
            if (!path.empty())
               scan_source(path, "gmat-function", script_path_);
            inspect_commands(function->GetFunctionControlSequence(),
                             path.empty() ? object_where : path, {}, depth + 1);
            ObjectMap* function_objects = function->GetFunctionObjectMap();
            if (function_objects != nullptr)
               inspect_objects(*function_objects, path.empty() ? object_where : path,
                               visited, depth + 1);
         }
      }
   }

   std::string json() const
   {
      std::string result = "{";
      result += "\"python_calls\":" + array(report_.python_calls);
      result += ",\"matlab_calls\":" + array(report_.matlab_calls);
      result += ",\"outputs\":" + array(report_.outputs);
      result += ",\"files\":" + array(report_.files);
      result += ",\"risks\":" + array(report_.risks);
      result += ",\"unknown\":" + array(report_.unknown);
      result += ",\"truncated\":{";
      result += "\"python_calls\":" + std::string(report_.python_truncated ? "true" : "false");
      result += ",\"matlab_calls\":" + std::string(report_.matlab_truncated ? "true" : "false");
      result += ",\"outputs\":" + std::string(report_.outputs_truncated ? "true" : "false");
      result += ",\"files\":" + std::string(report_.files_truncated ? "true" : "false");
      result += ",\"risks\":" + std::string(report_.risks_truncated ? "true" : "false");
      result += ",\"unknown\":" + std::string(report_.unknown_truncated ? "true" : "false");
      result += "}}";
      return result;
   }

   Moderator* moderator_;
   std::filesystem::path script_path_;
   std::filesystem::path output_directory_;
   std::string engine_directory_;
   CheckReport report_;
   std::set<std::string> scanned_files_;
   // Every word in the scanned sources. A refused read of a parameter is an
   // unknown only when the script may have set it.
   std::set<std::string> script_words_;
   bool scripts_complete_ = true;
   struct PendingRead {
      std::string parameter;
      std::string where;
   };
   std::vector<PendingRead> pending_unexposed_;
};

}  // namespace

std::string inspect_mission(Moderator* moderator, const std::string& script_path,
                            const std::string& output_directory,
                            const std::string& engine_directory)
{
   return Inspector(moderator, script_path, output_directory, engine_directory).run();
}

