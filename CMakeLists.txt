cmake_minimum_required(VERSION 3.16)
project(flipperone-ps1-emulator LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

find_package(SDL2 REQUIRED)

add_library(emulator_common
    src/dsp/display_config.cpp
    src/dsp/display_pipeline.cpp
    src/input/input_mapper.cpp)
target_include_directories(emulator_common PUBLIC src)
target_compile_options(emulator_common PRIVATE -Wall -Wextra -O2)

add_executable(flipperone-ps1-emulator
    src/main.cpp
    src/core/libretro_host.cpp
    src/backend/simulator_backend.cpp
    src/backend/sdl_audio.cpp
    src/backend/flipctl_backend.cpp)
target_link_libraries(flipperone-ps1-emulator PRIVATE emulator_common SDL2::SDL2 ${CMAKE_DL_LIBS})
target_compile_options(flipperone-ps1-emulator PRIVATE -Wall -Wextra -O2)

include(CTest)
if(BUILD_TESTING)
    add_executable(pipeline_tests tests/pipeline_tests.cpp)
    target_link_libraries(pipeline_tests PRIVATE emulator_common)
    target_compile_options(pipeline_tests PRIVATE -Wall -Wextra -O2)
    add_test(NAME pipeline_tests COMMAND pipeline_tests)

    add_executable(display_config_tests tests/display_config_tests.cpp)
    target_link_libraries(display_config_tests PRIVATE emulator_common)
    target_compile_options(display_config_tests PRIVATE -Wall -Wextra -O2)
    add_test(NAME display_config_tests COMMAND display_config_tests)

    add_executable(simulator_backend_tests tests/simulator_backend_tests.cpp src/backend/simulator_backend.cpp src/backend/sdl_audio.cpp)
    target_link_libraries(simulator_backend_tests PRIVATE emulator_common SDL2::SDL2)
    target_compile_options(simulator_backend_tests PRIVATE -Wall -Wextra -O2)
    add_test(NAME simulator_backend_tests COMMAND simulator_backend_tests)
    set_tests_properties(simulator_backend_tests PROPERTIES
        ENVIRONMENT "SDL_VIDEODRIVER=dummy;SDL_AUDIODRIVER=dummy")

    add_executable(flipctl_backend_tests tests/flipctl_backend_tests.cpp src/backend/flipctl_backend.cpp src/backend/sdl_audio.cpp)
    target_link_libraries(flipctl_backend_tests PRIVATE emulator_common SDL2::SDL2)
    target_compile_options(flipctl_backend_tests PRIVATE -Wall -Wextra -O2)
    add_test(NAME flipctl_backend_tests COMMAND flipctl_backend_tests)
    set_tests_properties(flipctl_backend_tests PROPERTIES ENVIRONMENT "SDL_VIDEODRIVER=dummy")

    add_library(mock_libretro SHARED tests/mock_libretro.cpp)
    target_include_directories(mock_libretro PRIVATE src)
    target_compile_options(mock_libretro PRIVATE -Wall -Wextra -O2)
    add_executable(host_tests tests/host_tests.cpp src/core/libretro_host.cpp)
    target_link_libraries(host_tests PRIVATE emulator_common ${CMAKE_DL_LIBS})
    target_compile_options(host_tests PRIVATE -Wall -Wextra -O2)
    add_test(NAME host_tests COMMAND host_tests $<TARGET_FILE:mock_libretro>)
    add_test(NAME simulator_smoke COMMAND flipperone-ps1-emulator
        --core $<TARGET_FILE:mock_libretro>
        --rom ${CMAKE_CURRENT_SOURCE_DIR}/tests/mock.rom
        --backend sim
        --display-config ${CMAKE_CURRENT_BINARY_DIR}/smoke-display.conf
        --system-dir ${CMAKE_CURRENT_BINARY_DIR}/smoke-system
        --save-dir ${CMAKE_CURRENT_BINARY_DIR}/smoke-saves)
    set_tests_properties(simulator_smoke PROPERTIES
        ENVIRONMENT "SDL_VIDEODRIVER=dummy;SDL_AUDIODRIVER=dummy")
    add_test(NAME flipctl_smoke COMMAND flipperone-ps1-emulator
        --core $<TARGET_FILE:mock_libretro>
        --rom ${CMAKE_CURRENT_SOURCE_DIR}/tests/mock.rom
        --backend flipctl --no-audio
        --display-config ${CMAKE_CURRENT_BINARY_DIR}/flipctl-smoke-display.conf
        --system-dir ${CMAKE_CURRENT_BINARY_DIR}/flipctl-smoke-system
        --save-dir ${CMAKE_CURRENT_BINARY_DIR}/flipctl-smoke-saves)
    set_tests_properties(flipctl_smoke PROPERTIES ENVIRONMENT "SDL_VIDEODRIVER=dummy")
    add_test(NAME display_config_cli COMMAND ${CMAKE_COMMAND}
        -DEMULATOR=$<TARGET_FILE:flipperone-ps1-emulator>
        -DCORE=$<TARGET_FILE:mock_libretro>
        -DROM=${CMAKE_CURRENT_SOURCE_DIR}/tests/mock.rom
        -DTEST_DIR=${CMAKE_CURRENT_BINARY_DIR}/config-cli-test
        -P ${CMAKE_CURRENT_SOURCE_DIR}/tests/display_config_cli.cmake)
    add_test(NAME backend_cli COMMAND ${CMAKE_COMMAND}
        -DEMULATOR=$<TARGET_FILE:flipperone-ps1-emulator>
        -P ${CMAKE_CURRENT_SOURCE_DIR}/tests/backend_cli.cmake)
endif()
