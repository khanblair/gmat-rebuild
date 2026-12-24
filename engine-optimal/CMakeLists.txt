# CSALT on IPOPT, without SNOPT.
#
# Builds NASA's CSALT sources, unchanged, with our SNOPT stand-in headers
# (include/) and the IPOPT backend (src/). Links the GMAT libraries that
# scripts/build-engine built. Nothing under third_party/ is changed.
#
# scripts/build-optimal passes the GMAT compile flags, the GMAT library paths and
# the macOS settings on the command line.

cmake_minimum_required(VERSION 3.20)
project(engine_optimal LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

set(GMAT_CSALT_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../third_party/gmat/src/csalt"
    CACHE PATH "NASA CSALT source folder")
set(GMAT_SAMPLES_CSALT_DIR
    "${CMAKE_CURRENT_SOURCE_DIR}/../third_party/gmat/application/samples/CSALT"
    CACHE PATH "NASA CSALT sample folder (the brachistochrone driver)")
set(IPOPT_ROOT "/opt/homebrew/opt/ipopt" CACHE PATH "IPOPT install prefix")
set(BOOST_INCLUDE_DIR "/opt/homebrew/opt/boost/include"
    CACHE PATH "Boost headers used by CSALT's sparse matrix code")
set(GMAT_FRAMEWORK_DIR "" CACHE PATH "Folder with the built GMAT libraries")
set(GMAT_BASE_LIBRARY "" CACHE FILEPATH "Built libGmatBase")
set(GMAT_UTIL_LIBRARY "" CACHE FILEPATH "Built libGmatUtil")

if(NOT EXISTS "${IPOPT_ROOT}/include/coin-or/IpIpoptApplication.hpp")
  message(FATAL_ERROR "IPOPT headers not found under IPOPT_ROOT=${IPOPT_ROOT}")
endif()
if(NOT EXISTS "${GMAT_CSALT_DIR}/src/executive/Trajectory.cpp")
  message(FATAL_ERROR "CSALT sources not found under ${GMAT_CSALT_DIR}")
endif()
if(NOT GMAT_BASE_LIBRARY OR NOT GMAT_UTIL_LIBRARY)
  message(FATAL_ERROR "Set GMAT_BASE_LIBRARY and GMAT_UTIL_LIBRARY (see scripts/build-optimal)")
endif()

find_library(IPOPT_LIBRARY NAMES ipopt PATHS "${IPOPT_ROOT}/lib"
             NO_DEFAULT_PATH REQUIRED)

# The CSALT source list, as in CSALT's own CMakeLists.txt (SnoptOptimizer.cpp
# is included; IpoptOptimizer.cpp and util/IPOPTWrapper.cpp are not).
set(CSALT_SOURCE_FILES
    src/collutils/NLPFuncUtil.cpp
    src/collutils/DecisionVector.cpp
    src/collutils/NLPFuncUtil_Coll.cpp
    src/collutils/NLPFunctionData.cpp
    src/collutils/LobattoIIIA_4Order.cpp
    src/collutils/LobattoIIIASeparated.cpp
    src/collutils/NLPFuncUtil_MultiPoint.cpp
    src/collutils/LobattoIIIA_8Order.cpp
    src/collutils/NLPFuncUtil_Path.cpp
    src/collutils/NLPFuncUtil_AlgPath.cpp
    src/collutils/NLPFuncUtilRadau.cpp
    src/collutils/LobattoIIIA_6Order.cpp
    src/collutils/ProblemCharacteristics.cpp
    src/collutils/LobattoIIIA_4HSOrder.cpp
    src/collutils/NLPFuncUtil_ImplicitRK.cpp
    src/collutils/DecVecTypeBetts.cpp
    src/collutils/ImplicitRungeKutta.cpp
    src/collutils/LobattoIIIA_2Order.cpp
    src/util/RadauMathUtil.cpp
    src/util/LobattoIIIaMathUtil.cpp
    src/util/SNOPTFunctionWrapper.cpp
    src/util/LowThrustException.cpp
    src/util/BaryLagrangeInterpolator.cpp
    src/util/SparseMatrixUtil.cpp
    src/util/ScaleUtility.cpp
    src/util/ScalingUtility.cpp
    src/util/GuessGenerator.cpp
    src/util/ArrayTrajectoryData.cpp
    src/util/OCHTrajectoryData.cpp
    src/util/TrajectorySegment.cpp
    src/util/DummyPathFunction.cpp
    src/util/TrajectoryData.cpp
    src/util/OCHTrajectorySegment.cpp
    src/util/DummyPathFunction2.cpp
    src/util/ModEqDynamics.cpp
    src/executive/ExecutionInterface.cpp
    src/executive/ImplicitRKPhase.cpp
    src/executive/RadauPhase.cpp
    src/executive/OrbitPhase.cpp
    src/executive/SnoptOptimizer.cpp
    src/executive/Phase.cpp
    src/executive/Trajectory.cpp
    src/executive/OrbitTrajectory.cpp
    src/userfunutils/BoundData.cpp
    src/userfunutils/OptimalControlFunction.cpp
    src/userfunutils/PathFuncProperties.cpp
    src/userfunutils/FunctionOutputData.cpp
    src/userfunutils/UserFunctionManager.cpp
    src/userfunutils/UserPointFunctionManager.cpp
    src/userfunutils/PathFunctionContainer.cpp
    src/userfunutils/UserFunctionProperties.cpp
    src/userfunutils/FunctionInputData.cpp
    src/userfunutils/UserPathFunctionManager.cpp
    src/userfunutils/PointFunctionContainer.cpp
    src/userfunutils/JacobianData.cpp
    src/userfunutils/UserPointFunction.cpp
    src/userfunutils/OrbitPointFunction.cpp
    src/userfunutils/FunctionContainer.cpp
    src/userfunutils/UserPathFunction.cpp
    src/userfunutils/OrbitPathFunction.cpp
    src/userfunutils/UserFunction.cpp
)
list(TRANSFORM CSALT_SOURCE_FILES PREPEND "${GMAT_CSALT_DIR}/")

add_library(csalt_optimal STATIC
    ${CSALT_SOURCE_FILES}
    src/snoptProblem.cpp
    src/ipopt_solve.cpp
    src/stop_callback.cpp
)

target_include_directories(csalt_optimal
  PUBLIC
    "${CMAKE_CURRENT_SOURCE_DIR}/include"
    "${GMAT_CSALT_DIR}/src"
    "${GMAT_CSALT_DIR}/src/include"
    "${GMAT_CSALT_DIR}/src/collutils"
    "${GMAT_CSALT_DIR}/src/executive"
    "${GMAT_CSALT_DIR}/src/userfunutils"
    "${GMAT_CSALT_DIR}/src/util"
    "${IPOPT_ROOT}/include/coin-or"
    "${BOOST_INCLUDE_DIR}"
  PRIVATE
    "${CMAKE_CURRENT_SOURCE_DIR}/src"
)
target_compile_definitions(csalt_optimal PRIVATE _DYNAMICLINK CSALT_EXPORTS EXP_STL)
target_link_libraries(csalt_optimal
  PUBLIC
    "${IPOPT_LIBRARY}"
    "${GMAT_BASE_LIBRARY}"
    "${GMAT_UTIL_LIBRARY}"
)

# Test programs run from the build folder, and find the GMAT and IPOPT
# libraries at run time.
set(CMAKE_BUILD_RPATH "${GMAT_FRAMEWORK_DIR};${IPOPT_ROOT}/lib")

add_executable(test_snopt_problem test/test_snopt_problem.cpp)
target_link_libraries(test_snopt_problem PRIVATE csalt_optimal)

add_executable(test_brachistochrone
    test/test_brachistochrone.cpp
    "${GMAT_SAMPLES_CSALT_DIR}/src/CsaltDriver.cpp"
    "${GMAT_SAMPLES_CSALT_DIR}/1-Brachistochrone/DriverBrach.cpp"
    "${GMAT_SAMPLES_CSALT_DIR}/1-Brachistochrone/PathObjBrach.cpp"
    "${GMAT_SAMPLES_CSALT_DIR}/1-Brachistochrone/PointObjBrach.cpp"
)
target_include_directories(test_brachistochrone
  PRIVATE "${GMAT_SAMPLES_CSALT_DIR}/include")
target_link_libraries(test_brachistochrone PRIVATE csalt_optimal)
