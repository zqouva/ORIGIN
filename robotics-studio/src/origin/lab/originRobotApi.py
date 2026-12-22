"""ORIGIN robot model references and visual simulation joint commands.

Positions are radians for rotary joints, meters for prismatic joints. Values read
here are snapshots, not sensor measurements. This API never commands hardware.
"""
import json
import math
import _origin_robot

_model = json.loads(_origin_robot.snapshot())


def list_joints():
    return [dict(joint) for joint in _model['joints']]


def list_links():
    return [dict(link) for link in _model['links']]


def _resolve(parts, reference):
    if not isinstance(reference, str):
        raise TypeError('part reference must be a string')
    exact = [part for part in parts if part['id'] == reference]
    if exact:
        return exact[0]
    named = [part for part in parts if part['name'] == reference]
    if len(named) != 1:
        raise ValueError('unknown or ambiguous part name: ' + reference)
    return named[0]


def joint(reference):
    return dict(_resolve(_model['joints'], reference))


def link(reference):
    return dict(_resolve(_model['links'], reference))


def set_position(reference, position):
    target = _resolve(_model['joints'], reference)
    if not target['controllable']:
        raise ValueError('joint cannot be driven directly: ' + reference)
    if isinstance(position, bool) or not isinstance(position, (int, float)) or not math.isfinite(position):
        raise ValueError('position must be a finite number')
    if (target['lower'] is not None and position < target['lower']) or (target['upper'] is not None and position > target['upper']):
        raise ValueError('position outside model limits: ' + reference)
    _origin_robot.set_position(target['id'], float(position))
    target['position'] = float(position)
