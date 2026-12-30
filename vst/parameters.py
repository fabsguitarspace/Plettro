"""Generate DPF parameters from the same port definitions used by Carla."""
import json
import sys
from rdflib import Graph, Namespace, RDF, RDFS, URIRef

lv = Namespace("http://lv2plug.in/ns/lv2core#")
units = Namespace("http://lv2plug.in/ns/extensions/units#")
g = Graph().parse("../lv2/plettro.ttl")
plugin = URIRef("urn:guido-rizzi:plettro")
ports = sorted(g.objects(plugin, lv.port), key=lambda p: int(g.value(p, lv["index"])))
# VST hosts need the inputs first, wherever later LV2 versions added them.
ports = sorted(ports[4:], key=lambda p: (p, RDF.type, lv.OutputPort) in g)
if sys.argv[1:] == ["map"]:
    print("// LV2 port of each VST parameter, inputs first.")
    print("static constexpr unsigned kPorts[] = {", ",".join(str(g.value(p, lv["index"])) for p in ports), "};")
    print("static constexpr unsigned kParameters =", len(ports), ";")
    print("static constexpr unsigned kInputs =", sum((p, RDF.type, lv.InputPort) in g for p in ports), ";")
    raise SystemExit
for index, p in enumerate(ports):
    flags = ["kParameterIsOutput" if (p, RDF.type, lv.OutputPort) in g else "kParameterIsAutomatable"]
    for prop, flag in [(lv.integer, "kParameterIsInteger"), (lv.toggled, "kParameterIsBoolean")]:
        if (p, lv.portProperty, prop) in g:
            flags.append(flag)
    print("case", index, ":{")
    print("p.hints =", "|".join(flags), ";")
    for key in ["name", "symbol"]:
        print(f"p.{key} =", json.dumps(str(g.value(p, lv[key]))), ";")
    for key, name in [("minimum", "min"), ("maximum", "max"), ("default", "def")]:
        print(f"p.ranges.{name} =", int(g.value(p, lv[key]) or 0), ";")
    unit = {units.ms:"ms", units.bpm:"BPM", units.pc:"%", units.db:"dB"}.get(g.value(p, units.unit), "")
    print("p.unit =", json.dumps(unit), ";")
    items = sorted((int(g.value(i, RDF.value)), str(g.value(i, RDFS.label)))
                   for i in g.objects(p, lv.scalePoint))
    if items:
        print(f"p.enumValues.count={len(items)}; p.enumValues.restrictedMode=true;")
        print(f"auto* a=new ParameterEnumerationValue[{len(items)}]; p.enumValues.values=a;")
        for i, (value, label) in enumerate(items):
            print(f"a[{i}].label={json.dumps(label)}; a[{i}].value={value};")
    print("break;}")
