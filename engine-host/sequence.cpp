// Mission sequence: walks GMAT's command tree the way the mission tree does
// (MissionTree::ExpandChildCommand) and sends one part per command. Names follow
// MissionTree::AppendCommand and ComposeNodeName, with the per-type counters the
// GUI keeps while it builds the tree.

#include "sequence.hpp"

#include <cstddef>
#include <map>
#include <regex>
#include <stdexcept>
#include <string>

#include "GmatCommand.hpp"
#include "Moderator.hpp"
#include "gmatdefs.hpp"
#include "protocol.hpp"

namespace {

constexpr std::size_t kNoParent = static_cast<std::size_t>(-1);
// U+FFFD, written in place of each byte that is not valid UTF-8.
const char kReplacementChar[] = "\xEF\xBF\xBD";

std::string bool_json(bool value)
{
   return value ? "true" : "false";
}

// Length of the valid UTF-8 character that starts at index. Returns 0 when the bytes there are not one.
std::size_t utf8_length(const std::string& text, std::size_t index)
{
   const auto first = static_cast<unsigned char>(text[index]);
   if (first < 0x80)
      return 1;
   const std::size_t length = first >= 0xc2 && first <= 0xdf   ? 2
                              : first >= 0xe0 && first <= 0xef ? 3
                              : first >= 0xf0 && first <= 0xf4 ? 4
                                                               : 0;
   if (length == 0 || index + length > text.size())
      return 0;
   for (std::size_t offset = 1; offset < length; ++offset) {
      const auto next = static_cast<unsigned char>(text[index + offset]);
      if (next < 0x80 || next > 0xbf)
         return 0;
   }
   const auto second = static_cast<unsigned char>(text[index + 1]);
   if ((first == 0xe0 && second < 0xa0) || (first == 0xed && second > 0x9f) ||
       (first == 0xf0 && second < 0x90) || (first == 0xf4 && second > 0x8f))
      return 0;
   return length;
}

// Returns the text as valid UTF-8, at most limit bytes. Bad bytes become U+FFFD.
// The cut falls between characters, so no character is split. truncated says
// whether text was left out.
std::string utf8_prefix(const std::string& text, std::size_t limit, bool& truncated)
{
   std::string out;
   std::size_t index = 0;
   truncated = false;
   while (index < text.size()) {
      const std::size_t length = utf8_length(text, index);
      const std::size_t step = length == 0 ? 1 : length;
      const std::string piece = length == 0 ? std::string(kReplacementChar) : text.substr(index, length);
      if (out.size() + piece.size() > limit) {
         truncated = true;
         break;
      }
      out += piece;
      index += step;
   }
   return out;
}

// Replaces the first occurrence, as wxString::Replace(old, new, false) does in the mission tree.
std::string replace_first(std::string text, const std::string& from, const std::string& to)
{
   const std::size_t at = text.find(from);
   if (at != std::string::npos)
      text.replace(at, from.size(), to);
   return text;
}

bool starts_with(const std::string& text, const std::string& prefix)
{
   return text.compare(0, prefix.size(), prefix) == 0;
}

// The GUI's name for the type: GMAT assignments show as Equation, BeginScript as ScriptEvent.
std::string display_type(const std::string& type)
{
   if (type == "GMAT")
      return "Equation";
   if (type == "BeginScript")
      return "ScriptEvent";
   return type;
}

// Counters and names of the commands already read, as the GUI keeps them while it builds the tree.
struct Names {
   std::map<std::string, int> counters;
   std::map<const GmatCommand*, std::string> shown;
};

// Name of a command that is not a branch end (MissionTree::ComposeNodeName). A command
// with no name, or one named after its type, takes the type and its count.
std::string counted_name(GmatCommand* command, Names& names, int& serial)
{
   const std::string type = command->GetTypeName();
   const std::string shown_type = display_type(type);
   serial = ++names.counters[type];
   std::string name = command->GetName();
   if (name.empty() || name == shown_type)
      name = shown_type + std::to_string(serial);
   names.shown[command] = name;
   return name;
}

// Name of a branch end (MissionTree::AppendCommand). An unnamed Else is "Else" with the
// count of the If it belongs to. Any other unnamed end is "End" and the name of the branch it closes.
std::string branch_end_name(GmatCommand* command, const Names& names, int parent_serial)
{
   const std::string name = command->GetName();
   if (!name.empty())
      return name;
   if (command->IsOfType("Else"))
      return "Else" + std::to_string(parent_serial);
   const std::string type = command->GetTypeName();
   GmatCommand* branch = command->GetNext();
   std::string branch_type;
   std::string label = type;
   if (branch != nullptr) {
      branch_type = branch->GetTypeName();
      const auto found = names.shown.find(branch);
      label = found != names.shown.end() ? found->second : branch_type;
   }
   if (starts_with(label, branch_type + " "))
      label = replace_first(label, branch_type, type);
   if (starts_with(label, "End") || starts_with(label, "Else"))
      return replace_first(label, "End", "End ");
   return "End " + label;
}

struct Walk {
   Channel& channel;
   Names names;
   std::size_t counted = 0;
   std::size_t emitted = 0;
   bool depth_truncated = false;
   bool open = true;
};

void send_node(Walk& walk, GmatCommand* command, const std::string& name, std::size_t index,
               std::size_t parent, std::size_t depth, bool has_children, bool children_truncated)
{
   bool script_cut = false;
   bool name_cut = false;
   const std::string script = utf8_prefix(command->GetGeneratingString(Gmat::NO_COMMENTS),
                                          kSequenceTextLimit, script_cut);
   const std::string shown = utf8_prefix(name, kSequenceTextLimit, name_cut);
   const std::string parent_json = parent == kNoParent ? "null" : std::to_string(parent);
   walk.open = walk.channel.send(
      FrameType::Sequence,
      "{" + json_string("kind", "command") + ",\"index\":" + std::to_string(index) +
         ",\"parent\":" + parent_json + ",\"depth\":" + std::to_string(depth) + "," +
         json_string("type", command->GetTypeName()) + "," + json_string("name", shown) + "," +
         json_string("script", script) + ",\"script_truncated\":" + bool_json(script_cut) +
         ",\"has_children\":" + bool_json(has_children) +
         ",\"children_truncated\":" + bool_json(children_truncated) + "}");
}

// Visits one command and, for a branch, its children. A child chain ends when it
// returns to the branch command, as the mission tree stops there.
void visit(Walk& walk, GmatCommand* command, std::size_t depth, std::size_t parent,
           int parent_serial)
{
   if (!walk.open)
      return;
   if (++walk.counted > kSequenceWalkLimit)
      throw std::runtime_error("the mission sequence is too long to read");
   const std::size_t index = walk.counted - 1;
   const bool has_children = command->GetChildCommand(0) != nullptr;
   const bool descend = has_children && depth + 1 <= kSequenceDepthLimit;
   const bool children_truncated = has_children && !descend;
   if (children_truncated)
      walk.depth_truncated = true;
   int serial = 0;
   std::string name;
   if (command->IsOfType("BranchEnd"))
      name = branch_end_name(command, walk.names, parent_serial);
   else
      name = counted_name(command, walk.names, serial);
   if (walk.emitted < kSequenceNodeLimit) {
      ++walk.emitted;
      send_node(walk, command, name, index, parent, depth, has_children, children_truncated);
   }
   if (!descend)
      return;
   for (Integer child_no = 0; walk.open; ++child_no) {
      GmatCommand* child = command->GetChildCommand(child_no);
      if (child == nullptr)
         break;
      for (GmatCommand* next = child; next != nullptr && next != command && walk.open;
           next = next->GetNext())
         visit(walk, next, depth + 1, index, serial);
   }
}

}  // namespace

bool is_sequence_request(const std::string& json)
{
   static const std::regex exact(
      "^\\s*\\{\\s*\\\"action\\\"\\s*:\\s*\\\"sequence\\\"\\s*\\}\\s*$");
   return std::regex_match(json, exact);
}

void send_sequence_error(Channel& channel, const std::string& message)
{
   bool cut = false;
   const std::string text = utf8_prefix(message, kSequenceTextLimit, cut);
   channel.send(FrameType::Sequence,
                "{" + json_string("kind", "error") + "," + json_string("message", text) + "}");
}

bool send_sequence_tree(Moderator* moderator, Channel& channel)
{
   Walk walk{channel};
   for (GmatCommand* command = moderator->GetFirstCommand(); command != nullptr && walk.open;
        command = command->GetNext())
      visit(walk, command, 0, kNoParent, 0);
   if (!walk.open)
      return false;
   return channel.send(FrameType::Sequence,
                       "{" + json_string("kind", "sequence-end") +
                          ",\"commands\":" + std::to_string(walk.counted) +
                          ",\"commands_truncated\":" +
                          bool_json(walk.counted > kSequenceNodeLimit) +
                          ",\"depth_truncated\":" + bool_json(walk.depth_truncated) + "}");
}
