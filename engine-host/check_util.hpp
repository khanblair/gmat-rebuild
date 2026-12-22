#ifndef GMAT_REBUILD_ENGINE_HOST_CHECK_UTIL_HPP
#define GMAT_REBUILD_ENGINE_HOST_CHECK_UTIL_HPP

// Small helpers shared by the pre-run check. They live in a header so that
// check.cpp stays under the 500-line limit.

#include <cstddef>
#include <cstdint>
#include <filesystem>
#include <set>
#include <sstream>
#include <string>
#include <vector>

#include "GmatBase.hpp"
#include "protocol.hpp"

inline std::string absolute_path(const std::string& value, const std::filesystem::path& base)
{
   const std::filesystem::path path(value);
   std::error_code error;
   const auto resolved = std::filesystem::weakly_canonical(
      path.is_absolute() ? path : base / path, error);
   return error ? std::string() : resolved.string();
}

// True when a resolved path is the engine folder or lies below it. An empty
// engine folder means "unknown", so nothing is inside it.
inline bool inside_engine(const std::string& resolved, const std::string& engine_directory)
{
   if (engine_directory.empty() || resolved.empty())
      return false;
   return resolved == engine_directory || resolved.rfind(engine_directory + "/", 0) == 0;
}

inline std::string source_location(const std::filesystem::path& path, std::size_t line)
{
   return path.lexically_normal().string() + ":" + std::to_string(line);
}

inline std::string entry(const std::string& kind, const std::string& name,
                         const std::string& where)
{
   return "{" + json_string("kind", kind) + "," + json_string("name", name) +
          "," + json_string("where", where) + "}";
}

inline std::string file_entry(const std::string& kind, const std::string& path,
                              const std::string& where, bool inside)
{
   return "{" + json_string("kind", kind) + "," + json_string("path", path) +
          "," + json_string("where", where) +
          ",\"inside_engine\":" + (inside ? "true}" : "false}");
}

inline std::string output_entry(const std::string& field, const std::string& command,
                                const std::string& path, const std::string& where,
                                bool inside)
{
   return "{" + json_string("field", field) + "," + json_string("command", command) +
          "," + json_string("path", path) + "," + json_string("where", where) +
          ",\"inside_engine\":" + (inside ? "true}" : "false}");
}

constexpr std::size_t kCheckEntryLimit = 1000;

// One limit for every nested walk: command children, GmatFunction bodies and
// owned objects all count their depth against it.
constexpr std::size_t kCheckMaxDepth = 32;

inline void add(std::vector<std::string>& values, std::set<std::string>& seen,
                bool& truncated, const std::string& value)
{
   if (!seen.insert(value).second)
      return;
   if (values.size() >= kCheckEntryLimit) {
      truncated = true;
      return;
   }
   values.push_back(value);
}

inline std::string array(const std::vector<std::string>& values)
{
   std::ostringstream result;
   result << '[';
   for (std::size_t index = 0; index < values.size(); ++index) {
      if (index != 0)
         result << ',';
      result << values[index];
   }
   result << ']';
   return result.str();
}

inline std::string object_parameter(GmatBase* object, const std::string& name)
{
   try {
      const Integer id = object->GetParameterID(name);
      if (id >= 0)
         return object->GetStringParameter(id);
   } catch (const BaseException&) {
   }
   return {};
}

#endif
