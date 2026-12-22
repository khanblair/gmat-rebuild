#ifndef GMAT_REBUILD_ENGINE_HOST_SEQUENCE_HPP
#define GMAT_REBUILD_ENGINE_HOST_SEQUENCE_HPP

#include <cstddef>
#include <string>

class Moderator;
class Channel;

// Mission sequence: the commands of a loaded script, as GMAT's mission tree
// holds them. Nothing runs; the tree is only read.

// Most command parts one request sends. Commands beyond it are counted, not sent.
constexpr std::size_t kSequenceNodeLimit = 1000;
// Deepest branch level read. Children below it are not read and are flagged.
constexpr std::size_t kSequenceDepthLimit = 32;
// Most commands one request may count before it is refused as malformed.
constexpr std::size_t kSequenceWalkLimit = 100000;
// Most script text bytes sent for one command. A longer text is cut and flagged.
constexpr std::size_t kSequenceTextLimit = 64 * 1024;

// True when the payload is exactly {"action":"sequence"}.
bool is_sequence_request(const std::string& json);

// Sends one `error` part on frame type 13. The host stays usable.
void send_sequence_error(Channel& channel, const std::string& message);

// Sends one `sequence` part per command in mission-tree order, then `sequence-end`.
// Returns false when the channel closed before the answer was complete.
// Throws when GMAT or the walk limit stops the read.
bool send_sequence_tree(Moderator* moderator, Channel& channel);

#endif
