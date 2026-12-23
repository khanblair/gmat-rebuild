# These are the 59 resource names in docs/scope/gmat-parity.md. Deprecated
# aliases and plugin model subtypes are not separate resource pages there.
EXPECTED_RESOURCE_TYPES = (
    "Spacecraft",
    "ChemicalTank",
    "ChemicalThruster",
    "ElectricTank",
    "ElectricThruster",
    "SolarPowerSystem",
    "NuclearPowerSystem",
    "Plate",
    "Imager",
    "FieldOfView",
    "SolarSystem",
    "CelestialBody",
    "Barycenter",
    "LibrationPoint",
    "CoordinateSystem",
    "ForceModel",
    "Propagator",
    "PlanetographicRegion",
    "GroundStation",
    "Formation",
    "ImpulsiveBurn",
    "FiniteBurn",
    "ThrustHistoryFile",
    "ThrustSegment",
    "FileInterface",
    "ReportFile",
    "EphemerisFile",
    "XYPlot",
    "GroundTrack",
    "OrbitView",
    "OpenFramesInterface",
    "DynamicDataDisplay",
    "DifferentialCorrector",
    "Yukon",
    "FminconOptimizer",
    "SNOPT",
    "VF13ad",
    "ContactLocator",
    "EclipseLocator",
    "IntrusionLocator",
    "BatchEstimator",
    "ExtendedKalmanFilter",
    "Smoother",
    "Simulator",
    "ErrorModel",
    "EstimatedParameter",
    "ProcessNoiseModel",
    "TrackingFileSet",
    "AcceptFilter",
    "RejectFilter",
    "Antenna",
    "Receiver",
    "Transmitter",
    "Transponder",
    "Variable",
    "Array",
    "String",
    "GmatFunction",
    "MatlabFunction",
)

ACCEPTED_RESOURCE_OMISSIONS = {
    "CelestialBody": "abstract base; Create needs a concrete body type",
    "FieldOfView": "abstract base; Create needs a concrete field of view type",
    "SolarSystem": "built-in singleton, not a Create resource",
    "FminconOptimizer": "MATLAB runtime and plugin are not built",
    "SNOPT": "private optimizer plugin is not shipped",
    "VF13ad": "private optimizer plugin is not shipped",
    "MatlabFunction": "MATLAB interface plugin is not built",
}

ENGINE_RESOURCE_NAMES = {
    "Propagator": "PropSetup",
}

# Keep the count per type exact. Variable.Value is read from its bare script
# assignment by the app because RealVar does not return text for that slot.
# StringVar also has a Value slot, but does not include it in parameterCount,
# so the host never scans that slot and reports no skip for String.
ACCEPTED_FIELD_SKIPS = {
    "ChemicalThruster": (
        1, "MassFlowRate: Thruster omits AppliedThrustMag, leaving this read-only slot empty"
    ),
    "ElectricThruster": (
        1, "MassFlowRate: Thruster omits AppliedThrustMag, leaving this read-only slot empty"
    ),
    "GroundStation": (
        1, "LOCATION_UNITS_3: BodyFixedPoint's missing comma leaves this read-only slot empty"
    ),
    "PlanetographicRegion": (
        1, "LOCATION_UNITS_3: BodyFixedPoint's missing comma leaves this read-only slot empty"
    ),
    "Variable": (
        1, "Value: RealVar does not return parameter text; the app reads the bare script assignment"
    ),
}


def describe_case(start, wait_ready, send, frame, finish):
    sock, process, _ = start("check-clean.script", "describe")
    wait_ready(sock)
    send(sock, "describe")
    resources = {}
    duplicate_resources = []
    commands = []
    summary = None
    end = None
    while end is None:
        message = frame(sock)
        if message is None:
            raise RuntimeError("host closed during describe")
        if message[0] == 11:
            part = message[1]
            kind = part.get("kind")
            if kind == "resource-type":
                name = part["name"]
                if name in resources:
                    duplicate_resources.append(name)
                else:
                    resources[name] = part
            elif kind == "commands":
                commands.extend(part.get("names", []))
            elif kind == "summary":
                summary = part
            else:
                raise RuntimeError("unknown describe part: " + repr(part))
        elif message[0] == 6:
            end = message[1]
    if end.get("status") != "completed" or end.get("engine_status") != 1:
        raise RuntimeError("describe ended badly: " + repr(end))
    if summary is None:
        raise RuntimeError("describe sent no summary")
    validate_resources(resources, duplicate_resources, summary)
    validate_units(resources)
    spacecraft = resources.get("Spacecraft")
    if spacecraft is None:
        raise RuntimeError("describe did not list Spacecraft")
    if not any(field.get("name") == "SMA" for field in spacecraft.get("fields", [])):
        raise RuntimeError("Spacecraft has no SMA field: " + repr(spacecraft))
    if "Propagate" not in commands:
        raise RuntimeError("describe did not list the Propagate command")
    expect_default(spacecraft, "DryMass", "850")
    expect_default(spacecraft, "DateFormat", "TAIModJulian")
    expect_choices(spacecraft, "SPADSRPInterpolationMethod", ["Bilinear", "Bicubic"])
    expect_choices_include(spacecraft, "DateFormat", ["TAIModJulian", "UTCGregorian"])
    expect_default(resources["ReportFile"], "LeftJustify", "On")
    propagator = resources["PropSetup"]
    propagator_fields = {field.get("name") for field in propagator["fields"]}
    missing_propagator_fields = {"Type", "FM", "InitialStepSize", "Accuracy"} - propagator_fields
    if missing_propagator_fields:
        raise RuntimeError("PropSetup lacks fields: " + repr(sorted(missing_propagator_fields)))
    fov = resources.get("ConicalFOV") or resources.get("FieldOfView")
    if fov is None:
        raise RuntimeError("describe did not list FieldOfView")
    expect_default(fov, "Alpha", "255")
    expect_unit(resources["ChemicalTank"], "Pressure", "kPa")
    finish(sock, process)


def validate_units(resources):
    # A unit the host sends is never empty, never a placeholder and never over 32 bytes.
    for resource in resources.values():
        for field in resource.get("fields", []):
            unit = field.get("unit")
            if unit is None:
                continue
            if (not unit or len(unit) > 32 or "?" in unit or unit == "TBD" or
                    any(ord(char) < 0x20 or ord(char) == 0x7f for char in unit)):
                raise RuntimeError(resource["name"] + "." + str(field.get("name")) +
                                   " sent an unusable unit: " + repr(unit))


def expect_unit(resource, name, unit):
    resource_name = resource["name"]
    field = next((f for f in resource.get("fields", []) if f.get("name") == name), None)
    if field is None:
        raise RuntimeError(resource_name + " has no " + name + " field")
    if field.get("unit") != unit:
        raise RuntimeError(resource_name + "." + name + " unit is " + repr(field.get("unit")) +
                           ", expected " + repr(unit))


def validate_resources(resources, duplicate_resources, summary):
    expected = set(EXPECTED_RESOURCE_TYPES)
    accepted = ACCEPTED_RESOURCE_OMISSIONS
    if len(EXPECTED_RESOURCE_TYPES) != 59 or len(expected) != 59:
        raise RuntimeError("test resource list must contain 59 distinct names")
    if set(accepted) - expected or any(not reason for reason in accepted.values()):
        raise RuntimeError("accepted omission is not an expected resource")
    if set(ACCEPTED_FIELD_SKIPS) - expected or any(
        count != 1 or not reason for count, reason in ACCEPTED_FIELD_SKIPS.values()
    ):
        raise RuntimeError("accepted field skip is not a named parity resource")
    if duplicate_resources:
        raise RuntimeError("describe repeated resource types: " + repr(duplicate_resources))
    if summary.get("resource_types_truncated") is not False:
        raise RuntimeError("describe truncated resource types: " + repr(summary))
    skipped_types = summary.get("skipped_types")
    if not isinstance(skipped_types, int) or skipped_types < 0:
        raise RuntimeError("describe gave an invalid skipped count: " + repr(summary))
    actual = set(resources)
    missing = sorted(name for name in expected
                     if ENGINE_RESOURCE_NAMES.get(name, name) not in actual)
    unaccepted = [name for name in missing if name not in accepted]
    if unaccepted:
        raise RuntimeError("describe omitted unaccepted resource types: " + repr(unaccepted))
    for name in expected - set(missing):
        engine_name = ENGINE_RESOURCE_NAMES.get(name, name)
        resource = resources[engine_name]
        if resource.get("fields_truncated") is not False:
            raise RuntimeError(name + " fields were truncated: " + repr(resource))
        skip_count, skip_reason = ACCEPTED_FIELD_SKIPS.get(name, (0, ""))
        if resource.get("skipped_fields") != skip_count:
            raise RuntimeError(name + " skipped fields (expected " + str(skip_count) +
                               "): " + repr(resource) + "; " + skip_reason)
        fields = resource.get("fields")
        if not isinstance(fields, list):
            raise RuntimeError(name + " did not send a field list: " + repr(resource))
        field_names = [field.get("name") for field in fields]
        if len(field_names) != len(set(field_names)):
            raise RuntimeError(name + " repeated field names: " + repr(resource))


def expect_default(resource, name, value):
    resource_name = resource["name"]
    field = next((f for f in resource.get("fields", []) if f.get("name") == name), None)
    if field is None:
        raise RuntimeError(resource_name + " has no " + name + " field")
    if field.get("default") != value:
        raise RuntimeError(resource_name + "." + name + " default is " + repr(field.get("default")) +
                           ", expected " + repr(value))


def expect_choices(resource, name, choices):
    resource_name = resource["name"]
    field = next((f for f in resource.get("fields", []) if f.get("name") == name), None)
    if field is None:
        raise RuntimeError(resource_name + " has no " + name + " field")
    if field.get("choices") != choices:
        raise RuntimeError(resource_name + "." + name + " choices are " + repr(field.get("choices")) +
                           ", expected " + repr(choices))


def expect_choices_include(resource, name, choices):
    resource_name = resource["name"]
    field = next((f for f in resource.get("fields", []) if f.get("name") == name), None)
    if field is None:
        raise RuntimeError(resource_name + " has no " + name + " field")
    listed = field.get("choices") or []
    missing = [choice for choice in choices if choice not in listed]
    if missing:
        raise RuntimeError(resource_name + "." + name + " choices lack " + repr(missing) +
                           "; got " + repr(listed))
