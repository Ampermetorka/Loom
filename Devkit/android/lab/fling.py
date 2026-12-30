def result(doc, scene, variant):
    if doc.get("variant") != variant or doc.get("done") is not True:
        raise ValueError(f"expected a completed {variant} run")
    runs = doc["scenes"].get(scene, [])
    if len(runs) != 1:
        raise ValueError(f"expected one {scene} run")
    run = runs[0]
    if run["error"] or run["presented"] < 11:
        raise ValueError(run["error"] or "insufficient presentations")
    history = scene == "history-fling"
    expected = ["f8597704992", *(["history"] * 10)] if history else ["list"] * 10
    visits = run["checkpoints"]
    if run["input"] != expected or len(visits) != 11 or not all(visits):
        raise ValueError("missing touches or visible rows")
    for leg in (visits[:6], visits[5:]):
        if all(set(v) == set(leg[0]) for v in leg[1:]):
            raise ValueError("no motion in one direction")
    if history:
        oldest = [min(map(int, v)) for v in visits]
        if max(map(int, visits[0])) - min(oldest[:6]) < 50:
            raise ValueError("did not cross the initial 50-message history window")
        if oldest[-1] <= min(oldest[:6]):
            raise ValueError("did not return toward newer messages")
    if sum(run["swift_first"].values()) != run["counts"]["swift_frames"]:
        raise ValueError("Swift calls and first causes disagree")
    gaps = run["gaps"]
    if len({g["frame"] for g in gaps}) != 10 or len(gaps) != 10 or any(
        a["gap_ms"] < b["gap_ms"] for a, b in zip(gaps, gaps[1:])
    ):
        raise ValueError("expected the ten longest presentation gaps")
    return run
