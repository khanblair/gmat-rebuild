//------------------------------------------------------------------------------
// snopt.h: stand-in for the SNOPT header that CSALT includes.
//
// CSALT reaches the optimizer only through the class in snoptProblem.hpp. This
// header declares the two callback types CSALT passes in: the user function
// and the STOP callback. Their argument lists match the declarations in CSALT's
// own SNOPTFunctionWrapper.hpp, which is NASA code we do not edit.
//
// This file does not copy any SNOPT text. It only names what CSALT uses.
//------------------------------------------------------------------------------
#ifndef CSALT_OPTIMAL_SNOPT_H
#define CSALT_OPTIMAL_SNOPT_H

// CSALT defines these before its includes. The guards only cover a use that
// does not come through CSALT, and the defined tokens are the same.
#ifndef SNOPT_INTEGER
#define SNOPT_INTEGER int
#endif

#ifndef SNOPT_DOUBLE
#define SNOPT_DOUBLE double
#endif

// User function: fills F (objective row first) and G (in sparsity order).
typedef void (*snoptUserFun)(SNOPT_INTEGER* Status, SNOPT_INTEGER* n,
                             SNOPT_DOUBLE x[], SNOPT_INTEGER* needF,
                             SNOPT_INTEGER* nF, SNOPT_DOUBLE F[],
                             SNOPT_INTEGER* needG, SNOPT_INTEGER* neG,
                             SNOPT_DOUBLE G[], char* cu, SNOPT_INTEGER* lencu,
                             SNOPT_INTEGER iu[], SNOPT_INTEGER* leniu,
                             SNOPT_DOUBLE ru[], SNOPT_INTEGER* lenru);

// STOP callback: called once per iteration. Setting *iAbort to a nonzero value
// asks the solver to stop.
typedef void (*snoptStopFun)(SNOPT_INTEGER* iAbort, SNOPT_INTEGER KTcond[],
                             SNOPT_INTEGER* MjrPrt, SNOPT_INTEGER* minimz,
                             SNOPT_INTEGER* m, SNOPT_INTEGER* maxS,
                             SNOPT_INTEGER* n, SNOPT_INTEGER* nb,
                             SNOPT_INTEGER* nnCon0, SNOPT_INTEGER* nnCon,
                             SNOPT_INTEGER* nnObj0, SNOPT_INTEGER* nnObj,
                             SNOPT_INTEGER* nS, SNOPT_INTEGER* itn,
                             SNOPT_INTEGER* nMajor, SNOPT_INTEGER* nMinor,
                             SNOPT_INTEGER* nSwap, SNOPT_DOUBLE* condHz,
                             SNOPT_INTEGER* iObj, SNOPT_DOUBLE* sclObj,
                             SNOPT_DOUBLE* ObjAdd, SNOPT_DOUBLE* fMrt,
                             SNOPT_DOUBLE* PenNrm, SNOPT_DOUBLE* step,
                             SNOPT_DOUBLE* prInf, SNOPT_DOUBLE* duInf,
                             SNOPT_DOUBLE* vimax, SNOPT_DOUBLE* virel,
                             SNOPT_INTEGER hs[], SNOPT_INTEGER* ne,
                             SNOPT_INTEGER* nlocJ, SNOPT_INTEGER locJ[],
                             SNOPT_INTEGER indJ[], SNOPT_DOUBLE Jcol[],
                             SNOPT_INTEGER* negCon, SNOPT_DOUBLE Ascale[],
                             SNOPT_DOUBLE bl[], SNOPT_DOUBLE bu[],
                             SNOPT_DOUBLE fCon[], SNOPT_DOUBLE gCon[],
                             SNOPT_DOUBLE gObj[], SNOPT_DOUBLE yCon[],
                             SNOPT_DOUBLE pi[], SNOPT_DOUBLE rc[],
                             SNOPT_DOUBLE rg[], SNOPT_DOUBLE x[], char cu[],
                             SNOPT_INTEGER* lencu, SNOPT_INTEGER iu[],
                             SNOPT_INTEGER* leniu, SNOPT_DOUBLE ru[],
                             SNOPT_INTEGER* lenru, char cw[],
                             SNOPT_INTEGER* lencw, SNOPT_INTEGER iw[],
                             SNOPT_INTEGER* leniw, SNOPT_DOUBLE rw[],
                             SNOPT_INTEGER* lenrw);

#endif // CSALT_OPTIMAL_SNOPT_H
