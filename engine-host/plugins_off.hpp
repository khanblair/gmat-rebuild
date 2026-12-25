#ifndef GMAT_REBUILD_ENGINE_HOST_PLUGINS_OFF_HPP
#define GMAT_REBUILD_ENGINE_HOST_PLUGINS_OFF_HPP

#include <cstdlib>
#include <string>

// True when `line` of the engine's startup file is a PLUGIN line that the user turned off.
//
// GMAT_PLUGINS_OFF holds the names, comma separated. A plugin's name is the last part of the
// path on its PLUGIN line, for example libGmatEstimation. A name that no line holds does
// nothing. With the variable unset or empty no line is left out, so the startup file is the
// same as without this check.
inline bool plugin_is_off(const std::string& line)
{
   const char* listed = std::getenv("GMAT_PLUGINS_OFF");
   if (listed == nullptr || *listed == '\0')
      return false;
   const auto equals = line.find('=');
   if (equals == std::string::npos || line.substr(0, equals).find("PLUGIN") != 0)
      return false;
   const auto start = line.find_first_not_of(" \t", equals + 1);
   if (start == std::string::npos)
      return false;
   const auto end = line.find_last_not_of(" \t\r");
   const std::string value = line.substr(start, end - start + 1);
   const auto slash = value.find_last_of('/');
   const std::string name = slash == std::string::npos ? value : value.substr(slash + 1);
   if (name.empty() || name.find(',') != std::string::npos)
      return false;
   return ("," + std::string(listed) + ",").find("," + name + ",") != std::string::npos;
}

#endif
