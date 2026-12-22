#include "solver_progress.hpp"

#include <cmath>
#include <iomanip>
#include <limits>
#include <set>
#include <sstream>
#include <utility>

#include "GmatCommand.hpp"
#include "protocol.hpp"
#include "Solver.hpp"
#include "SolverBranchCommand.hpp"

namespace {

bool solver_converged(const Solver* solver)
{
   if (solver == nullptr)
      return false;
   const Integer id = solver->GetParameterID("IntegerSolverStatus");
   if (id < 0)
      return false;
   const Integer status = solver->GetIntegerParameter(id);
   return status == Gmat::CONVERGED || status == Gmat::IN_TOLERANCE;
}

}  // namespace

SolverProgressListener::SolverProgressListener(SolverBranchCommand* branch, FrameSink sink)
   : branch_(branch), sink_(std::move(sink))
{
}

void SolverProgressListener::ConstraintChanged(std::string name, Real desired_value,
                                               Real value, Integer condition)
{
   if (!accept_callback())
      return;
   if (check_seen_ && variables_after_check_ && !goals_.empty() &&
       goals_.front().name == bounded_name(name, names_truncated_))
      next_iteration();
   begin_iteration();
   add_goal(name, desired_value, value, condition);
   check_seen_ = true;
   state_ = "checking-run";
   Solver* solver = current_solver();
   if (solver != nullptr && solver->GetState() == Solver::FINISHED &&
       branch_->GetStringParameter("SolveMode") == "RunInitialGuess") {
      const Integer goals_id = solver->GetParameterID("Goals");
      if (goals_id >= 0 &&
          !solver->GetStringArrayParameter(goals_id).empty() &&
          name == solver->GetStringArrayParameter(goals_id).back()) {
         state_ = "finished";
         emit_frame(true, solver_converged(solver) ? "converged" : "not-converged");
         final_solver_state_ = solver->GetState();
         final_emitted_ = true;
      }
   }
}

void SolverProgressListener::Convergence(bool value, std::string)
{
   if (sink_failed_ || final_emitted_)
      return;
   if (!iteration_started_)
      begin_iteration();
   state_ = "finished";
   emit_frame(true, value || solver_converged(current_solver()) ?
              "converged" : "not-converged");
   Solver* solver = current_solver();
   final_solver_state_ = solver == nullptr ? 0 : solver->GetState();
   final_emitted_ = true;
}

void SolverProgressListener::ObjectiveChanged(std::string name, Real value)
{
   if (!accept_callback())
      return;
   if (check_seen_ && variables_after_check_ && has_objective_)
      next_iteration();
   begin_iteration();
   objective_name_ = bounded_name(name, names_truncated_);
   objective_value_ = value;
   has_objective_ = true;
   check_seen_ = true;
   state_ = "checking-run";
}

void SolverProgressListener::VariabledChanged(std::string name, Real value)
{
   if (!accept_callback())
      return;
   Solver* solver = current_solver();
   const bool final_state = solver != nullptr && solver->GetState() == Solver::FINISHED;
   if (!final_state && branch_->GetStringParameter("SolveMode") != "RunInitialGuess" &&
       check_seen_ && !variables_.empty() &&
       variables_.front().name == bounded_name(name, names_truncated_) &&
       solver != nullptr && solver->GetState() == Solver::NOMINAL)
      next_iteration();
   begin_iteration();
   add_variable(name, value);
   if (check_seen_)
      variables_after_check_ = true;
   if (!check_seen_)
      state_ = "nominal";
}

void SolverProgressListener::VariabledChanged(std::string name, std::string& value)
{
   (void)name;
   (void)value;
}

void SolverProgressListener::finish()
{
   if (final_emitted_ || sink_failed_ || !iteration_started_)
      return;
   state_ = "finished";
   emit_frame(true, solver_converged(current_solver()) ? "converged" : "not-converged");
   Solver* solver = current_solver();
   final_solver_state_ = solver == nullptr ? 0 : solver->GetState();
   final_emitted_ = true;
}

void SolverProgressListener::begin_iteration()
{
   if (!iteration_started_) {
      iteration_started_ = true;
      iteration_ = 1;
   }
}

bool SolverProgressListener::accept_callback()
{
   if (sink_failed_)
      return false;
   if (!final_emitted_)
      return true;
   Solver* solver = current_solver();
   if (solver == nullptr || final_solver_state_ != Solver::FINISHED ||
       solver->GetState() != Solver::NOMINAL)
      return false;
   reset_pass();
   return true;
}

void SolverProgressListener::next_iteration()
{
   emit_frame(false, {});
   variables_.clear();
   goals_.clear();
   objective_name_.clear();
   has_objective_ = false;
   check_seen_ = false;
   variables_after_check_ = false;
   variables_truncated_ = false;
   goals_truncated_ = false;
   names_truncated_ = false;
   ++iteration_;
}

void SolverProgressListener::reset_pass()
{
   variables_.clear();
   goals_.clear();
   objective_name_.clear();
   has_objective_ = false;
   check_seen_ = false;
   variables_after_check_ = false;
   variables_truncated_ = false;
   goals_truncated_ = false;
   names_truncated_ = false;
   iteration_started_ = false;
   final_emitted_ = false;
   final_solver_state_ = 0;
   frames_dropped_ = false;
   iteration_ = 0;
   frames_sent_ = 0;
}

void SolverProgressListener::emit_frame(bool final, const std::string& status)
{
   if (sink_failed_ || !iteration_started_)
      return;
   if (!final && frames_sent_ >= kMaxFrames - 1) {
      frames_dropped_ = true;
      return;
   }
   if (final && frames_sent_ >= kMaxFrames) {
      frames_dropped_ = true;
      return;
   }

   Solver* solver = current_solver();
   if (solver == nullptr)
      return;
   std::ostringstream payload;
   const std::string solver_name = bounded_name(solver->GetName(), names_truncated_);
   const std::string solver_type = bounded_name(solver->GetTypeName(), names_truncated_);
   payload << "{" << json_string("name", solver_name)
           << "," << json_string("type", solver_type)
           << ",\"iteration\":" << iteration_
           << "," << json_string("state", state_)
           << ",\"final\":" << (final ? "true" : "false");
   if (final)
      payload << "," << json_string("status", status);
   payload << ",\"variables\":[";
   for (std::size_t index = 0; index < variables_.size(); ++index) {
      if (index != 0)
         payload << ',';
      payload << "{" << json_string("name", variables_[index].name)
              << ",\"value\":" << json_real(variables_[index].value) << "}";
   }
   payload << "],\"goals\":[";
   for (std::size_t index = 0; index < goals_.size(); ++index) {
      if (index != 0)
         payload << ',';
      payload << "{" << json_string("name", goals_[index].name)
              << ",\"desired\":" << json_real(goals_[index].desired)
              << ",\"achieved\":" << json_real(goals_[index].achieved)
              << ",\"condition\":" << goals_[index].condition << "}";
   }
   payload << "]";
   if (has_objective_)
      payload << ",\"objective\":{" << json_string("name", objective_name_)
              << ",\"value\":" << json_real(objective_value_) << "}";
   payload << ",\"variables_truncated\":"
           << (variables_truncated_ ? "true" : "false")
           << ",\"goals_truncated\":" << (goals_truncated_ ? "true" : "false")
           << ",\"names_truncated\":" << (names_truncated_ ? "true" : "false")
           << ",\"frames_dropped\":" << (frames_dropped_ ? "true" : "false")
           << "}";

   if (!sink_(payload.str()))
      sink_failed_ = true;
   else
      ++frames_sent_;
}

void SolverProgressListener::add_variable(const std::string& name, Real value)
{
   const std::string bounded = bounded_name(name, names_truncated_);
   for (Variable& variable : variables_) {
      if (variable.name == bounded) {
         variable.value = value;
         return;
      }
   }
   if (variables_.size() >= kMaxVariables) {
      variables_truncated_ = true;
      return;
   }
   variables_.push_back({bounded, value});
}

void SolverProgressListener::add_goal(const std::string& name, Real desired,
                                      Real achieved, Integer condition)
{
   const std::string bounded = bounded_name(name, names_truncated_);
   for (Goal& goal : goals_) {
      if (goal.name == bounded) {
         goal.desired = desired;
         goal.achieved = achieved;
         goal.condition = condition;
         return;
      }
   }
   if (goals_.size() >= kMaxGoals) {
      goals_truncated_ = true;
      return;
   }
   goals_.push_back({bounded, desired, achieved, condition});
}

std::string SolverProgressListener::bounded_name(const std::string& name, bool& truncated)
{
   if (name.size() <= kMaxNameLength)
      return name;
   truncated = true;
   std::size_t length = kMaxNameLength;
   while (length > 0 &&
          (static_cast<unsigned char>(name[length]) & 0xc0) == 0x80)
      --length;
   return name.substr(0, length);
}

std::string SolverProgressListener::json_real(Real value)
{
   if (std::isnan(value))
      return "\"NaN\"";
   if (std::isinf(value))
      return value < 0.0 ? "\"-Infinity\"" : "\"Infinity\"";
   std::ostringstream result;
   result << std::setprecision(std::numeric_limits<Real>::max_digits10) << value;
   return result.str();
}

Solver* SolverProgressListener::current_solver() const
{
   if (branch_ == nullptr)
      return nullptr;
   return dynamic_cast<Solver*>(branch_->GetClone(0));
}

SolverProgressRegistry::~SolverProgressRegistry() = default;

void SolverProgressRegistry::attach(GmatCommand* first_command,
                                    SolverProgressListener::FrameSink sink)
{
   std::set<const GmatCommand*> visited;
   attach_commands(first_command, std::move(sink), visited, attachments_);
}

void SolverProgressRegistry::attach(GmatCommand* first_command, Channel& channel)
{
   attach(first_command, [&channel](const std::string& payload) {
      return channel.send(FrameType::SolverProgress, payload);
   });
}

void SolverProgressRegistry::finish()
{
   for (Attachment& attachment : attachments_)
      attachment.listener->finish();
}

void SolverProgressRegistry::attach_commands(
   GmatCommand* first_command, SolverProgressListener::FrameSink sink,
   std::set<const GmatCommand*>& visited,
   std::vector<Attachment>& attachments)
{
   for (GmatCommand* command = first_command; command != nullptr;
        command = command->GmatCommand::GetNext()) {
      if (!visited.insert(command).second)
         break;
      auto* branch = dynamic_cast<SolverBranchCommand*>(command);
      if (branch != nullptr) {
         auto listener = std::make_unique<SolverProgressListener>(branch, sink);
         branch->AddListener(listener.get());
         attachments.push_back({branch, std::move(listener)});
      }
      for (Integer child = 0;; ++child) {
         GmatCommand* child_command = command->GetChildCommand(child);
         if (child_command == nullptr)
            break;
         attach_commands(child_command, sink, visited, attachments);
      }
   }
}
