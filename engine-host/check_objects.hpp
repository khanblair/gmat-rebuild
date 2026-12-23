#ifndef GMAT_REBUILD_ENGINE_HOST_CHECK_OBJECTS_HPP
#define GMAT_REBUILD_ENGINE_HOST_CHECK_OBJECTS_HPP

#include <cstddef>
#include <string>
#include <vector>

class GmatBase;

struct CheckFileField {
   std::string field;
   std::string path;
   bool output;
   bool external_python;
   // True for the entry that stands for an external object itself. It is
   // added even when no file field on the object is set.
   bool marker = false;
   // True when GMAT refused to read the value. The caller decides whether the
   // script could have set it.
   bool unexposed = false;
   // Object that exposed this field. Owned objects are flattened into the
   // parent's field list, so callers must use this object for parameters.
   GmatBase* owner = nullptr;
};

std::vector<CheckFileField> inspect_file_fields(GmatBase* object, std::size_t depth);

#endif
