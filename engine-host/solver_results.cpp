#include "host.hpp"

#include <map>
#include <set>

#include "GmatCommand.hpp"
#include "GmatGlobal.hpp"
#include "Solver.hpp"
#include "SolverBranchCommand.hpp"

namespace {

std::string solver_status_name(int status)
{
   switch (status) {
   case Gmat::CONVERGED: return "converged";
   case Gmat::IN_TOLERANCE: return "converged";
   default: return "not-converged";
   }
}

// A Simulator makes measurements, and a Kalman filter or smoother runs over a fixed span.
// None of them converges, so none is reported as a solver result. Differential correctors,
// optimizers and the batch estimator (BatchEstimatorBase, a Solver) do report convergence.
bool reports_convergence(const Solver* solver)
{
   return !solver->IsOfType("Simulator") && !solver->IsOfType("SeqEstimator") &&
          !solver->IsOfType("SmootherBase");
}

void collect_failed_solver_blocks(GmatCommand* start,
                                  std::map<std::string, int>& failed,
                                  std::set<const GmatCommand*>& visited)
{
   for (GmatCommand* cmd = start; cmd != nullptr; cmd = cmd->GmatCommand::GetNext()) {
      if (!visited.insert(cmd).second)
         break;
      if (auto* branch = dynamic_cast<SolverBranchCommand*>(cmd)) {
         if (auto* solver = dynamic_cast<Solver*>(branch->GetClone(0))) {
            try {
               const int parameter_id = solver->GetParameterID("IntegerSolverStatus");
               if (parameter_id >= 0) {
                  const int block_status = solver->GetIntegerParameter(parameter_id);
                  if (block_status < 0 && block_status != Gmat::UNKNOWN_STATUS)
                     failed[solver->GetName()] = block_status;
               }
            } catch (const BaseException&) {
            }
         }
      }
      for (Integer child_index = 0;; ++child_index) {
         GmatCommand* child = cmd->GetChildCommand(child_index);
         if (child == nullptr)
            break;
         collect_failed_solver_blocks(child, failed, visited);
      }
   }
}

}  // namespace

void EngineHost::send_solver_results()
{
   std::map<std::string, int> failed_blocks;
   std::set<const GmatCommand*> visited;
   collect_failed_solver_blocks(moderator_->GetFirstCommand(), failed_blocks, visited);
   auto emit = [this](const std::string& name, int status, const std::string& source) {
      channel_.send(FrameType::SolverResult,
                    "{" + json_string("name", name) +
                       "," + json_string("status", solver_status_name(status)) +
                       "," + json_string("source", source) + "}");
   };

   const ObjectMap* objects = moderator_->GetConfiguredObjectMap();
   std::set<std::string> emitted;
   if (objects != nullptr) {
      for (const auto& entry : *objects) {
         auto* solver = dynamic_cast<Solver*>(entry.second);
         if (solver == nullptr || !reports_convergence(solver))
            continue;
         int status = GmatGlobal::Instance()->GetSolverStatus(entry.first);
         std::string source = "engine-status";
         if (status == Gmat::UNKNOWN_STATUS) {
            const int parameter_id = solver->GetParameterID("IntegerSolverStatus");
            if (parameter_id >= 0)
               status = solver->GetIntegerParameter(parameter_id);
            source = "engine-object";
         }
         auto failed = failed_blocks.find(entry.first);
         if (failed != failed_blocks.end() && solver_status_name(status) == "converged") {
            status = failed->second;
            source = "engine-object";
         }
         if (receiver_.solver_failed()) {
            status = Gmat::FAILED;
            source = "message-history";
         }
         emitted.insert(entry.first);
         emit(entry.first, status, source);
      }
   }
   for (const auto& entry : failed_blocks) {
      if (emitted.insert(entry.first).second)
         emit(entry.first, entry.second, "engine-object");
   }
   if (emitted.empty() && receiver_.solver_failed())
      emit("unknown", Gmat::FAILED, "message-history");
}
