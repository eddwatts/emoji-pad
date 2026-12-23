"""PlatformIO custom target: stage the actual upload inputs (no USB operations)."""
Import("env")
from pathlib import Path
import shutil

def capture(source, target, env):
    expected = {0x0: "bootloader.bin", 0x8000: "partitions.bin", 0xe000: "boot_app0.bin"}
    build = Path(env.subst("$BUILD_DIR"))
    images = env.get("FLASH_EXTRA_IMAGES", [])
    inputs = {}
    for offset, file in images:
        address = int(env.subst(str(offset)), 0)
        if address in inputs:
            raise ValueError("Duplicate extra image offset")
        inputs[address] = Path(env.subst(str(file)))
    if set(inputs) != set(expected):
        raise ValueError(f"Unexpected PlatformIO upload layout: {inputs}")
    if int(env.subst("$ESP32_APP_OFFSET"), 0) != 0x10000:
        raise ValueError("Unexpected PlatformIO app offset")
    stage = build / "factory-inputs"
    stage.mkdir(exist_ok=True)
    for offset, name in expected.items():
        shutil.copyfile(inputs[offset], stage / name)
    # Only stage the application from this same build.
    shutil.copyfile(build / (env.subst("$PROGNAME") + ".bin"), stage / "firmware.bin")
    print("Factory upload inputs staged: " + str(stage))

env.AddCustomTarget("factory_inputs", ["$BUILD_DIR/${PROGNAME}.bin", "$BUILD_DIR/bootloader.bin", "$BUILD_DIR/partitions.bin"], [capture],
                    title="Prepare factory images", description="Stage factory flash inputs, no upload", always_build=True)
