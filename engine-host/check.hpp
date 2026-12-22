#ifndef GMAT_REBUILD_ENGINE_HOST_CHECK_HPP
#define GMAT_REBUILD_ENGINE_HOST_CHECK_HPP

#include <string>

class Moderator;

std::string inspect_mission(Moderator* moderator,
                            const std::string& script_path,
                            const std::string& output_directory,
                            const std::string& engine_directory);

#endif
