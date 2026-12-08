execute_process(
    COMMAND "${EMULATOR}" --core unused --rom unused --backend flipper
    RESULT_VARIABLE result OUTPUT_VARIABLE output ERROR_VARIABLE error TIMEOUT 10)
if(NOT result STREQUAL "1" OR NOT error MATCHES "core, ROM and a valid backend are required")
    message(FATAL_ERROR "Removed backend must be rejected: ${result}\n${output}\n${error}")
endif()

execute_process(
    COMMAND "${EMULATOR}" --help
    RESULT_VARIABLE result OUTPUT_VARIABLE output ERROR_VARIABLE error TIMEOUT 10)
string(FIND "${output}" "--backend flipctl|sim" backend_list)
if(NOT result STREQUAL "0" OR backend_list EQUAL -1)
    message(FATAL_ERROR "Help must list the available backends: ${result}\n${output}\n${error}")
endif()
