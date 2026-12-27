#include "fairverity.h"

#include <godot_cpp/classes/json.hpp>
#include <godot_cpp/classes/ref_counted.hpp>
#include <godot_cpp/core/class_db.hpp>
#include <godot_cpp/godot.hpp>

#include <memory>

namespace {

using namespace godot;

class FairVerityMovementValidator : public RefCounted {
    GDCLASS(FairVerityMovementValidator, RefCounted)

    FairVerityValidator *validator = nullptr;

protected:
    static void _bind_methods() {
        ClassDB::bind_method(D_METHOD("start"), &FairVerityMovementValidator::start);
        ClassDB::bind_method(D_METHOD("observe", "server_tick_ms", "world_position"),
                             &FairVerityMovementValidator::observe);
    }

public:
    ~FairVerityMovementValidator() override {
        fairverity_validator_free(validator);
    }

    int64_t start() {
        if (validator) {
            return FAIRVERITY_OK;
        }
        if (fairverity_abi_version() != FAIRVERITY_ABI_VERSION) {
            return FAIRVERITY_INTERNAL_ERROR;
        }
        return fairverity_validator_new(&validator);
    }

    Dictionary observe(int64_t server_tick_ms, const Vector3 &world_position) const {
        Dictionary result;
        if (!validator || server_tick_ms < 0) {
            result["status"] = FAIRVERITY_INVALID_ARGUMENT;
            return result;
        }

        FairVerityReport *report = nullptr;
        const int32_t status = fairverity_validator_observe(
            validator, static_cast<uint64_t>(server_tick_ms), world_position.x,
            world_position.y, world_position.z, &report);
        std::unique_ptr<FairVerityReport, decltype(&fairverity_report_free)> owner(
            report, fairverity_report_free);
        result["status"] = status;
        if (status != FAIRVERITY_OK) {
            return result;
        }

        FairVerityReportView view{};
        const int32_t view_status = fairverity_report_view(owner.get(), &view);
        if (view_status != FAIRVERITY_OK || !view.flags_json) {
            result["status"] = FAIRVERITY_INTERNAL_ERROR;
            return result;
        }
        const Variant flags = JSON::parse_string(String::utf8(view.flags_json));
        if (flags.get_type() != Variant::ARRAY) {
            result["status"] = FAIRVERITY_INTERNAL_ERROR;
            return result;
        }

        result["risk"] = view.risk;
        result["flags"] = flags;
        return result;
    }
};

void initialize(ModuleInitializationLevel level) {
    if (level == MODULE_INITIALIZATION_LEVEL_SCENE) {
        ClassDB::register_class<FairVerityMovementValidator>();
    }
}

void uninitialize(ModuleInitializationLevel) {}

} // namespace

extern "C" GDExtensionBool GDE_EXPORT fairverity_library_init(
    GDExtensionInterfaceGetProcAddress get_proc_address, GDExtensionClassLibraryPtr library,
    GDExtensionInitialization *initialization) {
    godot::GDExtensionBinding::InitObject init(get_proc_address, library, initialization);
    init.register_initializer(initialize);
    init.register_terminator(uninitialize);
    init.set_minimum_library_initialization_level(godot::MODULE_INITIALIZATION_LEVEL_SCENE);
    return init.init();
}
