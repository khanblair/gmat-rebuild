#ifndef GMAT_REBUILD_ENGINE_HOST_SUMMARY_HPP
#define GMAT_REBUILD_ENGINE_HOST_SUMMARY_HPP

#include <cstddef>
#include <string>

class Moderator;
class Channel;

// Command summary: the spacecraft state after each mission command, in a
// chosen coordinate system, read from a finished run.

// Most commands one request answers. A longer mission is cut off and flagged.
constexpr std::size_t kSummaryCommandLimit = 1000;
// Most summary text bytes sent for one command. A longer text is cut off and flagged.
constexpr std::size_t kSummaryTextLimit = 64 * 1024;

struct SummaryRequest {
   std::string coordinate_system;
   bool has_index = false;
   std::size_t index = 0;
};

// Reads a `summary` control payload. Returns false and sets error when the
// payload is malformed or has an unknown field.
bool parse_summary_request(const std::string& json, SummaryRequest& request,
                           std::string& error);

// Sends one `summary` frame per command, then a `summary-end` frame and `end`.
// Errors from GMAT are sent as an `error` frame, which ends the answer.
void send_command_summaries(Moderator* moderator, Channel& channel,
                            const SummaryRequest& request);

// Sends an `error` frame. The host stays usable for later requests.
void send_summary_error(Channel& channel, const std::string& message);

#endif
