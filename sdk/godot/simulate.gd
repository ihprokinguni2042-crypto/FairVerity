extends SceneTree


func _initialize() -> void:
	if not ClassDB.class_exists("FairVerityMovementValidator"):
		var load_status := GDExtensionManager.load_extension("res://fairverity.gdextension")
		if load_status != GDExtensionManager.LOAD_STATUS_OK:
			push_error("Could not load FairVerity extension: %s" % load_status)
			quit(1)
			return

	var validator: Variant = ClassDB.instantiate("FairVerityMovementValidator")
	if validator == null or validator.start() != 0:
		push_error("Could not start the FairVerity session")
		quit(1)
		return

	var positions: Array[float] = [0.0, 0.4, 10.4, 20.4, 30.4]
	for index in positions.size():
		var tick_ms := index * 100
		var report: Dictionary = validator.observe(tick_ms, Vector3(positions[index], 0.0, 0.0))
		if report["status"] != 0:
			push_error("Could not observe movement: %s" % report["status"])
			quit(1)
			return
		print(JSON.stringify({"tick_ms": tick_ms, "risk": report["risk"], "flags": report["flags"]}))
		if index == positions.size() - 1:
			if report["risk"] <= 0.0 or not report["flags"].has("speed_limit_exceeded"):
				push_error("Expected a confirmed movement signal")
				quit(1)
				return
		elif report["risk"] != 0.0:
			push_error("Expected zero risk before confirmation")
			quit(1)
			return

	quit()
