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
    expected = ["cp8597704993.8597704993.-1", *(["history"] * 10)] if history else ["list"] * 10
    visits = run["checkpoints"]
    if run["input"] != expected or len(visits) != 11 or not all(visits):
        raise ValueError("missing touches or visible rows")
    for leg in (visits[:6], visits[5:]):
        if all(set(v) == set(leg[0]) for v in leg[1:]):
            raise ValueError("no motion in one direction")
    if history:
        first = max(map(int, visits[0]))
        if first > 50 or max(int(key) for leg in visits[1:6] for key in leg) <= 50:
            raise ValueError("did not cross the initial 50-row allocation")
        if min(map(int, visits[-1])) > 50:
            raise ValueError("no return to the initial history window")
    if sum(run["swift_first"].values()) != run["counts"]["swift_frames"]:
        raise ValueError("Swift calls and first causes disagree")
    if "swift_draws" in run["counts"] or "swift_draw_first" in run:
        draws = run["counts"].get("swift_draws")
        if draws is None or draws != sum(run.get("swift_draw_first", {}).values()) or not (
            0 <= draws <= min(run["presented"], run["counts"]["swift_frames"])
        ):
            raise ValueError("Swift draws and first causes disagree")
    gaps = run["gaps"]
    if len({g["frame"] for g in gaps}) != 10 or len(gaps) != 10 or any(
        a["gap_ms"] < b["gap_ms"] for a, b in zip(gaps, gaps[1:])
    ):
        raise ValueError("expected the ten longest presentation gaps")
    return run
