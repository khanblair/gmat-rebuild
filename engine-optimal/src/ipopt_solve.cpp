//------------------------------------------------------------------------------
// IPOPT backend for the snoptProblemA stand-in.
//
// IPOPT asks for f, g and the gradients one at a time. The CSALT user function
// returns all of them in one call, so this file caches that call: the user
// function runs once per distinct x.
//
// Sign conventions (stated here because CSALT does not check them):
//   - IPOPT minimizes s * f, where s is +1 (Minimize), -1 (Maximize) or 0
//     (Feasible point, where the objective is dropped).
//   - IPOPT's multipliers satisfy  s*grad f + J'lambda - z_L + z_U = 0.
//   - Fmul[0] is 0. Fmul[i] = -s_eff * lambda[i-1] for constraint rows.
//   - xmul[j] = s_eff * (z_L[j] - z_U[j]).
//   - s_eff is s, or +1 when s is 0. So grad f = J' Fmul + xmul at the solution
//     for a minimization.
//------------------------------------------------------------------------------
#include "problem_view.hpp"
#include "stop_callback.hpp"

#include "IpIpoptApplication.hpp"
#include "IpTNLP.hpp"

#include <cmath>
#include <cstdio>
#include <exception>
#include <sstream>
#include <vector>

namespace {

// Maps IPOPT's return status to a SNOPT-style code. Anything not listed is an
// unrecoverable failure, so it can never read as solved.
int SnoptCodeFor(Ipopt::ApplicationReturnStatus status)
{
   switch (status)
   {
   case Ipopt::Solve_Succeeded:
      return kCodeSolved;
   case Ipopt::Infeasible_Problem_Detected:
      return kCodeInfeasible;
   case Ipopt::Maximum_Iterations_Exceeded:
   case Ipopt::Maximum_CpuTime_Exceeded:
   case Ipopt::Maximum_WallTime_Exceeded:
      return kCodeResourceLimit;
   case Ipopt::User_Requested_Stop:
      return kCodeUserStop;
   case Ipopt::Solved_To_Acceptable_Level:
   case Ipopt::Search_Direction_Becomes_Too_Small:
   case Ipopt::Diverging_Iterates:
   case Ipopt::Restoration_Failed:
   case Ipopt::Error_In_Step_Computation:
   case Ipopt::Invalid_Number_Detected:
      return kCodeNumerical;
   default:
      return kCodeUnrecoverable;
   }
}

// The IPOPT problem. It holds a copy of the view, so the arrays are CSALT's.
class CsaltTnlp : public Ipopt::TNLP
{
public:
   CsaltTnlp(const ProblemView& view, int objectiveSign);

   bool get_nlp_info(Ipopt::Index& n, Ipopt::Index& m, Ipopt::Index& nnz_jac_g,
                     Ipopt::Index& nnz_h_lag,
                     Ipopt::TNLP::IndexStyleEnum& index_style) override;

   bool get_bounds_info(Ipopt::Index n, Ipopt::Number* x_l,
                        Ipopt::Number* x_u, Ipopt::Index m,
                        Ipopt::Number* g_l, Ipopt::Number* g_u) override;

   bool get_starting_point(Ipopt::Index n, bool init_x, Ipopt::Number* x,
                           bool init_z, Ipopt::Number* z_L,
                           Ipopt::Number* z_U, Ipopt::Index m,
                           bool init_lambda, Ipopt::Number* lambda) override;

   bool eval_f(Ipopt::Index n, const Ipopt::Number* x, bool new_x,
               Ipopt::Number& obj_value) override;

   bool eval_grad_f(Ipopt::Index n, const Ipopt::Number* x, bool new_x,
                    Ipopt::Number* grad_f) override;

   bool eval_g(Ipopt::Index n, const Ipopt::Number* x, bool new_x,
               Ipopt::Index m, Ipopt::Number* g) override;

   bool eval_jac_g(Ipopt::Index n, const Ipopt::Number* x, bool new_x,
                   Ipopt::Index m, Ipopt::Index nele_jac, Ipopt::Index* iRow,
                   Ipopt::Index* jCol, Ipopt::Number* values) override;

   bool intermediate_callback(Ipopt::AlgorithmMode mode, Ipopt::Index iter,
                              Ipopt::Number obj_value, Ipopt::Number inf_pr,
                              Ipopt::Number inf_du, Ipopt::Number mu,
                              Ipopt::Number d_norm,
                              Ipopt::Number regularization_size,
                              Ipopt::Number alpha_du, Ipopt::Number alpha_pr,
                              Ipopt::Index ls_trials,
                              const Ipopt::IpoptData* ip_data,
                              Ipopt::IpoptCalculatedQuantities* ip_cq) override;

   void finalize_solution(Ipopt::SolverReturn status, Ipopt::Index n,
                          const Ipopt::Number* x, const Ipopt::Number* z_L,
                          const Ipopt::Number* z_U, Ipopt::Index m,
                          const Ipopt::Number* g, const Ipopt::Number* lambda,
                          Ipopt::Number obj_value,
                          const Ipopt::IpoptData* ip_data,
                          Ipopt::IpoptCalculatedQuantities* ip_cq) override;

   bool UserStopped() const { return stopped_; }

private:
   // Runs the CSALT user function at x, unless the last call was at the same x.
   bool Evaluate(const Ipopt::Number* x);

   ProblemView view_;
   int objectiveSign_;
   std::vector<int> gradIdx_;   // G entries in the objective row
   std::vector<int> jacIdx_;    // G entries in constraint rows, IPOPT order
   std::vector<double> fVals_;  // F from the last user call, size m + 1
   std::vector<double> gVals_;  // G from the last user call
   std::vector<double> xCache_; // x of the last user call
   bool haveCache_ = false;
   bool stopped_ = false;
};

CsaltTnlp::CsaltTnlp(const ProblemView& view, int objectiveSign)
   : view_(view),
     objectiveSign_(objectiveSign),
     fVals_(static_cast<size_t>(view.m + 1), 0.0),
     gVals_(view.iGfun.size(), 0.0),
     xCache_(static_cast<size_t>(view.n), 0.0)
{
   for (size_t k = 0; k < view_.iGfun.size(); ++k)
   {
      if (view_.iGfun[k] == 1)
         gradIdx_.push_back(static_cast<int>(k));
      else
         jacIdx_.push_back(static_cast<int>(k));
   }
}

bool CsaltTnlp::get_nlp_info(Ipopt::Index& n, Ipopt::Index& m,
                             Ipopt::Index& nnz_jac_g, Ipopt::Index& nnz_h_lag,
                             Ipopt::TNLP::IndexStyleEnum& index_style)
{
   n = view_.n;
   m = view_.m;
   nnz_jac_g = static_cast<Ipopt::Index>(jacIdx_.size());
   nnz_h_lag = 0; // limited-memory Hessian: no exact Hessian is supplied
   index_style = Ipopt::TNLP::C_STYLE;
   return true;
}

bool CsaltTnlp::get_bounds_info(Ipopt::Index n, Ipopt::Number* x_l,
                                Ipopt::Number* x_u, Ipopt::Index m,
                                Ipopt::Number* g_l, Ipopt::Number* g_u)
{
   for (Ipopt::Index i = 0; i < n; ++i)
   {
      x_l[i] = view_.xLB[i];
      x_u[i] = view_.xUB[i];
   }
   // Row 0 is the objective. Its bounds are not used, as in SNOPT.
   for (Ipopt::Index i = 0; i < m; ++i)
   {
      g_l[i] = view_.FLB[i + 1];
      g_u[i] = view_.FUB[i + 1];
   }
   return true;
}

bool CsaltTnlp::get_starting_point(Ipopt::Index n, bool init_x,
                                   Ipopt::Number* x, bool /*init_z*/,
                                   Ipopt::Number* /*z_L*/,
                                   Ipopt::Number* /*z_U*/,
                                   Ipopt::Index /*m*/, bool /*init_lambda*/,
                                   Ipopt::Number* /*lambda*/)
{
   if (!init_x)
      return false;
   for (Ipopt::Index i = 0; i < n; ++i)
      x[i] = view_.x[i];
   return true;
}

bool CsaltTnlp::Evaluate(const Ipopt::Number* x)
{
   if (stopped_)
      return false;
   if (haveCache_ && std::equal(x, x + view_.n, xCache_.begin()))
      return true;

   // The user function takes a non-const x, so it gets a copy.
   std::vector<double> xIn(x, x + view_.n);
   SNOPT_INTEGER status = 0;
   SNOPT_INTEGER n = view_.n;
   SNOPT_INTEGER needF = 1;
   SNOPT_INTEGER nF = view_.m + 1;
   SNOPT_INTEGER needG = 1;
   SNOPT_INTEGER neG = static_cast<SNOPT_INTEGER>(view_.iGfun.size());
   SNOPT_INTEGER lencu = 0;
   SNOPT_INTEGER leniu = 0;
   SNOPT_INTEGER lenru = view_.userDataLen;
   view_.userFun(&status, &n, xIn.data(), &needF, &nF, fVals_.data(),
                 &needG, &neG, gVals_.data(), nullptr, &lencu, nullptr,
                 &leniu, view_.userData, &lenru);
   if (status == -2)
   {
      stopped_ = true;
      return false;
   }
   haveCache_ = true;
   xCache_.assign(x, x + view_.n);
   return true;
}

bool CsaltTnlp::eval_f(Ipopt::Index /*n*/, const Ipopt::Number* x,
                       bool /*new_x*/, Ipopt::Number& obj_value)
{
   if (!Evaluate(x))
      return false;
   obj_value = objectiveSign_ == 0 ? 0.0 : objectiveSign_ * fVals_[0];
   return true;
}

bool CsaltTnlp::eval_grad_f(Ipopt::Index n, const Ipopt::Number* x,
                            bool /*new_x*/, Ipopt::Number* grad_f)
{
   if (!Evaluate(x))
      return false;
   for (Ipopt::Index j = 0; j < n; ++j)
      grad_f[j] = 0.0;
   if (objectiveSign_ == 0)
      return true;
   for (size_t t = 0; t < gradIdx_.size(); ++t)
   {
      const int k = gradIdx_[t];
      grad_f[view_.jGvar[k] - 1] += objectiveSign_ * gVals_[k];
   }
   return true;
}

bool CsaltTnlp::eval_g(Ipopt::Index /*n*/, const Ipopt::Number* x,
                       bool /*new_x*/, Ipopt::Index m, Ipopt::Number* g)
{
   if (!Evaluate(x))
      return false;
   for (Ipopt::Index i = 0; i < m; ++i)
      g[i] = fVals_[i + 1];
   return true;
}

bool CsaltTnlp::eval_jac_g(Ipopt::Index /*n*/, const Ipopt::Number* x,
                           bool /*new_x*/, Ipopt::Index /*m*/,
                           Ipopt::Index /*nele_jac*/, Ipopt::Index* iRow,
                           Ipopt::Index* jCol, Ipopt::Number* values)
{
   if (values == nullptr)
   {
      // Structure only: C style, so row = (CSALT row - 2) and column = (CSALT
      // variable - 1). The objective row is not in g, so CSALT row 1 is skipped.
      for (size_t t = 0; t < jacIdx_.size(); ++t)
      {
         const int k = jacIdx_[t];
         iRow[t] = view_.iGfun[k] - 2;
         jCol[t] = view_.jGvar[k] - 1;
      }
      return true;
   }
   if (!Evaluate(x))
      return false;
   for (size_t t = 0; t < jacIdx_.size(); ++t)
      values[t] = gVals_[jacIdx_[t]];
   return true;
}

bool CsaltTnlp::intermediate_callback(
   Ipopt::AlgorithmMode /*mode*/, Ipopt::Index iter,
   Ipopt::Number /*obj_value*/, Ipopt::Number inf_pr, Ipopt::Number inf_du,
   Ipopt::Number /*mu*/, Ipopt::Number /*d_norm*/,
   Ipopt::Number /*regularization_size*/, Ipopt::Number /*alpha_du*/,
   Ipopt::Number alpha_pr, Ipopt::Index /*ls_trials*/,
   const Ipopt::IpoptData* ip_data, Ipopt::IpoptCalculatedQuantities* ip_cq)
{
   if (stopped_)
      return false;
   if (view_.stopFun == nullptr)
      return true;

   // IPOPT may last have evaluated a trial point. CSALT's trajectory must
   // match the current iterate before its STOP callback reads it.
   std::vector<double> xCur(static_cast<size_t>(view_.n) + 1, 0.0);
   std::vector<double> zL(static_cast<size_t>(view_.n) + 1, 0.0);
   std::vector<double> zU(static_cast<size_t>(view_.n) + 1, 0.0);
   std::vector<double> gCur(static_cast<size_t>(view_.m) + 1, 0.0);
   std::vector<double> lamCur(static_cast<size_t>(view_.m) + 1, 0.0);
   if (!get_curr_iterate(ip_data, ip_cq, false, view_.n, xCur.data(),
                         zL.data(), zU.data(), view_.m, gCur.data(),
                         lamCur.data()))
      return true;
   if (!Evaluate(xCur.data()))
      return false;

   IterationValues values;
   values.iteration = static_cast<int>(iter);
   values.step = alpha_pr;
   values.feasibility = inf_pr;
   values.optimality = inf_du;
   values.objective = fVals_[0];
   const int abortFlag = CallStopFunction(view_, values);
   if (abortFlag != 0)
   {
      stopped_ = true;
      return false;
   }
   return true;
}

void CsaltTnlp::finalize_solution(
   Ipopt::SolverReturn /*status*/, Ipopt::Index n, const Ipopt::Number* x,
   const Ipopt::Number* z_L, const Ipopt::Number* z_U, Ipopt::Index m,
   const Ipopt::Number* /*g*/, const Ipopt::Number* lambda,
   Ipopt::Number /*obj_value*/, const Ipopt::IpoptData* /*ip_data*/,
   Ipopt::IpoptCalculatedQuantities* /*ip_cq*/)
{
   // Run the user function at the returned point, so CSALT's trajectory and
   // F match the answer. This is a no-op when the last call was at x.
   if (!stopped_)
      Evaluate(x);

   // Multiplier convention: see the top of this file.
   const double sEff = objectiveSign_ == 0 ? 1.0 : objectiveSign_;
   for (Ipopt::Index i = 0; i < n; ++i)
   {
      view_.x[i] = x[i];
      view_.xmul[i] = sEff * (z_L[i] - z_U[i]);
   }
   for (Ipopt::Index i = 0; i <= m; ++i)
      view_.F[i] = fVals_[i];
   view_.Fmul[0] = 0.0;
   for (Ipopt::Index i = 0; i < m; ++i)
      view_.Fmul[i + 1] = -sEff * lambda[i];
}

// Writes every option this backend sets. Options CSALT sets that do not apply
// (SNOPT's summary file and so on) are not passed on.
void ApplyOptions(Ipopt::SmartPtr<Ipopt::IpoptApplication>& app,
                  const SolverSettings& settings)
{
   Ipopt::SmartPtr<Ipopt::OptionsList> options = app->Options();
   options->SetStringValue("hessian_approximation", "limited-memory");
   options->SetNumericValue("tol", settings.optimalityTol);
   options->SetNumericValue("constr_viol_tol", settings.feasibilityTol);
   options->SetNumericValue("acceptable_constr_viol_tol",
                            settings.feasibilityTol);
   // Acceptable-level exits are off: only a converged solve reports success.
   options->SetIntegerValue("acceptable_iter", 0);
   options->SetIntegerValue("max_iter", settings.maxIterations);
   options->SetStringValue("nlp_scaling_method",
                           settings.skipScaling ? "none" : "gradient-based");
   options->SetIntegerValue("print_level", settings.printLevel);
   options->SetStringValue("sb", "yes");
   if (!settings.outputFile.empty())
   {
      options->SetStringValue("output_file", settings.outputFile);
      options->SetIntegerValue("file_print_level", 5);
   }
}

// True when every constraint and variable bound holds within tol.
bool WithinTolerance(const ProblemView& view, double tol)
{
   double worst = 0.0;
   for (int i = 0; i < view.m; ++i)
   {
      const double g = view.F[i + 1];
      if (!std::isfinite(g))
         return false;
      const double low = view.FLB[i + 1] - g;
      const double high = g - view.FUB[i + 1];
      if (low > worst)
         worst = low;
      if (high > worst)
         worst = high;
   }
   for (int j = 0; j < view.n; ++j)
   {
      const double low = view.xLB[j] - view.x[j];
      const double high = view.x[j] - view.xUB[j];
      if (low > worst)
         worst = low;
      if (high > worst)
         worst = high;
   }
   return worst <= tol;
}

} // namespace

int SolveWithIpopt(const ProblemView& view, const SolverSettings& settings)
{
   Ipopt::SmartPtr<Ipopt::IpoptApplication> app = IpoptApplicationFactory();
   ApplyOptions(app, settings);

   // An empty stream: no options file is read from the working folder.
   std::istringstream noOptionsFile;
   if (app->Initialize(noOptionsFile, false) != Ipopt::Solve_Succeeded)
   {
      std::fprintf(stderr, "IPOPT initialization failed\n");
      return kCodeUnrecoverable;
   }

   CsaltTnlp* adapter = new CsaltTnlp(view, settings.objectiveSign);
   Ipopt::SmartPtr<Ipopt::TNLP> tnlp = adapter;
   Ipopt::ApplicationReturnStatus status = Ipopt::Internal_Error;
   try
   {
      status = app->OptimizeTNLP(tnlp);
   }
   catch (const std::exception& error)
   {
      std::fprintf(stderr, "IPOPT threw: %s\n", error.what());
      return kCodeUnrecoverable;
   }

   int code = SnoptCodeFor(status);
   if (adapter->UserStopped())
   {
      code = kCodeUserStop;
   }
   else if (code == kCodeSolved && !WithinTolerance(view, settings.feasibilityTol))
   {
      // IPOPT said solved, but CSALT's own feasibility tolerance is not met.
      std::fprintf(stderr, "IPOPT reported solved, but a bound or constraint is "
                           "violated beyond the feasibility tolerance\n");
      code = kCodeNumerical;
   }
   return code;
}
