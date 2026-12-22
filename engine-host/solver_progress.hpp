#ifndef GMAT_REBUILD_ENGINE_HOST_SOLVER_PROGRESS_HPP
#define GMAT_REBUILD_ENGINE_HOST_SOLVER_PROGRESS_HPP

#include <functional>
#include <memory>
#include <set>
#include <string>
#include <vector>

#include "ISolverListener.hpp"

class GmatCommand;
class Solver;
class SolverBranchCommand;
class Channel;

class SolverProgressListener final : public ISolverListener {
public:
   using FrameSink = std::function<bool(const std::string&)>;

   SolverProgressListener(SolverBranchCommand* branch, FrameSink sink);

   void ConstraintChanged(std::string name, Real desired_value, Real value,
                          Integer condition = 0) override;
   void Convergence(bool value, std::string info = "") override;
   void ObjectiveChanged(std::string name, Real value) override;
   void VariabledChanged(std::string name, Real value) override;
   void VariabledChanged(std::string name, std::string& value) override;

   void finish();

private:
   struct Variable {
      std::string name;
      Real value;
   };

   struct Goal {
      std::string name;
      Real desired;
      Real achieved;
      Integer condition;
   };

   static const std::size_t kMaxVariables = 256;
   static const std::size_t kMaxGoals = 256;
   static const std::size_t kMaxNameLength = 256;
   static const std::size_t kMaxFrames = 1000;

   void begin_iteration();
   bool accept_callback();
   void next_iteration();
   void reset_pass();
   void emit_frame(bool final, const std::string& status);
   void add_variable(const std::string& name, Real value);
   void add_goal(const std::string& name, Real desired, Real achieved,
                 Integer condition);
   static std::string bounded_name(const std::string& name, bool& truncated);
   static std::string json_real(Real value);
   Solver* current_solver() const;

   SolverBranchCommand* branch_;
   FrameSink sink_;
   std::vector<Variable> variables_;
   std::vector<Goal> goals_;
   std::string objective_name_;
   Real objective_value_ = 0.0;
   bool has_objective_ = false;
   bool variables_truncated_ = false;
   bool goals_truncated_ = false;
   bool names_truncated_ = false;
   bool iteration_started_ = false;
   bool check_seen_ = false;
   bool variables_after_check_ = false;
   bool final_emitted_ = false;
   int final_solver_state_ = 0;
   bool frames_dropped_ = false;
   bool sink_failed_ = false;
   std::size_t iteration_ = 0;
   std::size_t frames_sent_ = 0;
   std::string state_ = "nominal";
};

class SolverProgressRegistry {
public:
   ~SolverProgressRegistry();

   void attach(GmatCommand* first_command, SolverProgressListener::FrameSink sink);
   void attach(GmatCommand* first_command, Channel& channel);
   void finish();

private:
   struct Attachment {
      SolverBranchCommand* branch;
      std::unique_ptr<SolverProgressListener> listener;
   };

   static void attach_commands(GmatCommand* first_command,
                               SolverProgressListener::FrameSink sink,
                               std::set<const GmatCommand*>& visited,
                               std::vector<Attachment>& attachments);

   std::vector<Attachment> attachments_;
};

#endif
