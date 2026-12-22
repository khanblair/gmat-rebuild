#ifndef GMAT_REBUILD_ENGINE_HOST_OPENFRAMES_FIELDS_HPP
#define GMAT_REBUILD_ENGINE_HOST_OPENFRAMES_FIELDS_HPP

#include <memory>
#include <string>
#include <vector>

#include "gmatdefs.hpp"
#include "Rvector.hpp"

// One setting of an OpenFrames resource: its script name and the GMAT
// parameter type the script parser uses to read and write it.
struct OpenFramesField {
   std::string name;
   Gmat::ParameterType type;
   // Start value of a vector setting. It must not be empty: GMAT's writer
   // saves an empty vector as [  ], which the parser cannot read back.
   RealArray defaults = {};
};

// Stores the values of a list of settings. Each typed accessor checks that
// the setting has the expected kind and throws GmatBaseException when it does
// not, so a wrong value kind is reported instead of stored.
class OpenFramesFieldValues {
public:
   OpenFramesFieldValues() = default;
   explicit OpenFramesFieldValues(std::vector<OpenFramesField> fields);

   std::size_t Size() const;
   // Index of the named setting, or -1 when the name is not in the list.
   int Find(const std::string& name) const;
   const OpenFramesField& Field(int index) const;

   bool GetBoolean(int index) const;
   void SetBoolean(int index, bool value);
   std::string GetOnOff(int index) const;
   void SetOnOff(int index, const std::string& value);
   Integer GetInteger(int index) const;
   void SetInteger(int index, Integer value);
   Real GetReal(int index) const;
   void SetReal(int index, Real value);
   std::string GetString(int index) const;
   void SetString(int index, const std::string& value);
   const Rvector& GetRvector(int index) const;
   void SetRvector(int index, const Rvector& value);
   // The script sets a vector one element at a time: element 0 starts a new
   // value and the later elements extend it.
   Real GetRvectorElement(int index, Integer element) const;
   void SetRvectorElement(int index, Integer element, Real value);
   const StringArray& GetStringArray(int index) const;
   // Sets element `element` of a string list. Index -1 or the list length
   // appends; any other index must refer to an existing element.
   void SetStringArray(int index, const std::string& value, Integer element);
   // Plain (unindexed) assignment: a string list gets the value appended, a
   // string is replaced.
   void AssignString(int index, const std::string& value);
   const BooleanArray& GetBooleanArray(int index) const;
   void SetBooleanArray(int index, const BooleanArray& value);

private:
   struct Slot {
      bool boolean = false;
      Integer integer = 0;
      Real real = 0.0;
      std::string text;
      // The numbers, and a vector built from them. Rvector's assignment
      // refuses a size change, so the vector is rebuilt and shared instead.
      RealArray reals;
      std::shared_ptr<const Rvector> vector;
      StringArray strings;
      BooleanArray flags;
   };

   void CheckIndex(int index) const;
   void RequireKind(int index, Gmat::ParameterType expected, const char* accessor) const;
   void StoreReals(int index, const RealArray& items);

   std::vector<OpenFramesField> fields_;
   std::vector<Slot> slots_;
};

// Returns "On" or "Off" for true or false.
std::string OpenFramesOnOff(bool value);

// True for the kinds the script may write inside square brackets.
bool OpenFramesAllowsBrackets(Gmat::ParameterType type);

#endif
