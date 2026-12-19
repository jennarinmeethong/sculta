# Boolean cut with an equal-radius sphere on a cylinder's axis now fails as self-intersecting

**Version:** `main` at `bdf8553` (0.4.8-dev), release build on Windows 11 x86_64.

## Reproduce

```bash
echo 'a = cyl(0.5,1) | move(0,-0.5,0.25) | cut(sphere(0.5) | rot(0,90,0) | move(0,-0.5,0))' | sculta eval
```

A second orientation fails the same way:

```bash
echo 'a = cyl(0.5,1) | rot(0,90,0) | move(0,1.0,-0.5) | cut(sphere(0.5) | rot(90,0,0) | move(0.25,1.0,-0.5))' | sculta eval
```

The sphere has the same radius as the cylinder and its centre is on the cylinder axis, so the two surfaces touch along a circle.

## Expected

A clean part. At `17e9091` both scripts pass strict mode.

## Actual

```text
ERR: line 1: invariant violation on 'a': self-intersecting surface on result (faces of one shell pass through each other) near (-0.494, -0.435, 0.205); reduce bevel/shell/solidify thickness or widen overlap/clearance (auto-rolled back)
```

With `--no-strict`, the first script returns the part (`V=503 F=1010 WT=ok NM=0 B=0 g=2 vol=0.345`) with `WARN: part 'a' has a self-intersecting surface`.

## Notes

- Changing the sphere radius to 0.49, 0.499, 0.501 or 0.51 makes both scripts pass.
- A search over the commits touching `crates/sculta-core/src` first failed at `ab7834c` (integration of #418). It is a merge commit and I have not narrowed it further.
- The root cause is unknown to me.
