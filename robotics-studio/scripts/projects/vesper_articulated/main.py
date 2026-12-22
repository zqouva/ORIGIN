"""Vesper virtual controller: small, bounded joint motions in ORIGIN Studio.

This controls the model and optional Rapier position motors. It is not a physical
robot driver, balance controller, sensor reader, or safety system.
"""
import math
import time
import origin_robot as robot

JOINTS = ('neck_yaw_joint', 'left_shoulder_pitch_joint', 'right_shoulder_pitch_joint')


def bounded(joint, value):
    """Stay inside the model's authored limits (not physical safety limits)."""
    lower, upper = joint['lower'], joint['upper']
    if lower is not None:
        value = max(lower, value)
    if upper is not None:
        value = min(upper, value)
    return value


def run(duration=4.0, steps=8):
    if not math.isfinite(duration) or duration <= 0 or not isinstance(steps, int) or steps < 1 or steps > 200:
        raise ValueError('duration and steps must be positive and finite')
    joints = [robot.joint(name) for name in JOINTS]
    baseline = [joint['position'] for joint in joints]
    print('Vesper virtual controller:', ', '.join(joint['name'] for joint in joints))
    for step in range(steps + 1):
        wave = 0.15 * math.sin(2 * math.pi * step / steps)
        for index, joint in enumerate(joints):
            direction = -1 if index == 2 else 1
            robot.set_position(joint['id'], bounded(joint, baseline[index] + direction * wave))
        if step != steps:
            time.sleep(duration / steps)
    print('Virtual motion complete.')


if __name__ == '__main__':
    run()
