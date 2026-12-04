set(config "${TEST_DIR}/display.conf")
file(MAKE_DIRECTORY "${TEST_DIR}")
file(REMOVE "${config}")
set(ENV{SDL_VIDEODRIVER} dummy)
set(ENV{SDL_AUDIODRIVER} dummy)

execute_process(
    COMMAND "${EMULATOR}" --core "${CORE}" --rom "${ROM}" --backend sim
        --display-config "${config}" --system-dir "${TEST_DIR}" --save-dir "${TEST_DIR}" --no-restore
    RESULT_VARIABLE result OUTPUT_VARIABLE output ERROR_VARIABLE error TIMEOUT 10)
if(NOT result STREQUAL "0" OR NOT EXISTS "${config}")
    message(FATAL_ERROR "Creating config through CLI failed: ${result}\n${output}\n${error}")
endif()

set(profile "gamma=0.7\ncontrast=1.2\nbrightness=-0.05\nsharpen=0\n")
file(WRITE "${config}" "${profile}")
execute_process(
    COMMAND "${EMULATOR}" --core "${CORE}" --rom "${ROM}" --backend sim
        --gamma 0.9 --display-config "${config}" --system-dir "${TEST_DIR}" --save-dir "${TEST_DIR}" --no-restore
    RESULT_VARIABLE result OUTPUT_VARIABLE output ERROR_VARIABLE error TIMEOUT 10)
if(NOT result STREQUAL "0" OR NOT output MATCHES "gamma=0.9, contrast=1.2, brightness=-0.05, sharpen=0")
    message(FATAL_ERROR "CLI precedence failed: ${result}\n${output}\n${error}")
endif()
file(READ "${config}" unchanged)
if(NOT unchanged STREQUAL profile)
    message(FATAL_ERROR "CLI overrides must not rewrite the config")
endif()

file(WRITE "${config}" "gamma=0\n")
execute_process(
    COMMAND "${EMULATOR}" --core "${CORE}" --rom "${ROM}" --backend sim
        --display-config "${config}" --system-dir "${TEST_DIR}" --save-dir "${TEST_DIR}"
    RESULT_VARIABLE result OUTPUT_VARIABLE output ERROR_VARIABLE error TIMEOUT 10)
if(NOT result STREQUAL "1" OR NOT error MATCHES "display.conf:1: invalid value for gamma")
    message(FATAL_ERROR "Invalid config must produce a nonzero exit with a diagnostic: ${result}\n${error}")
endif()
file(REMOVE "${config}")
