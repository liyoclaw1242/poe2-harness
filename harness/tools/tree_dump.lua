-- Dump the parts of a PoB passive tree (TreeData/<version>/tree.lua) the harness reads as JSON on stdout, loaded the
-- way PoB loads it (Classes/PassiveTree.lua: loadstring of the file text). For trees without a tree.json (1.0 on).
-- Usage (any cwd): luajit tree_dump.lua <PoB src dir> <tree version>
-- Output: { nodes = { ["<id>"] = { name, icon, isNotable, isKeystone, ascendancyName, options = { [key] = { name,
-- icon } } } }, classes = [ { name, ascendancies = [ { name } ] } ], spriteCoords = { ["skills.webp"] = ... } }
local src, version = arg[1], arg[2]
package.path = src .. "/../runtime/lua/?.lua;" .. package.path
local json = require("dkjson")

local f = assert(io.open(src .. "/TreeData/" .. version .. "/tree.lua", "r"))
local text = f:read("*a")
f:close()
local tree = assert(loadstring(text))()

local nodes = {}
for id, n in pairs(tree.nodes or {}) do
	if type(n) == "table" then
		local row = { name = n.name, icon = n.icon, isNotable = n.isNotable, isKeystone = n.isKeystone,
			ascendancyName = n.ascendancyName }
		if type(n.options) == "table" then
			row.options = {}
			for k, o in pairs(n.options) do
				if type(o) == "table" then row.options[tostring(k)] = { name = o.name, icon = o.icon } end
			end
		end
		nodes[tostring(id)] = row
	end
end
local classes = {}
for _, c in ipairs(tree.classes or {}) do
	local asc = {}
	for _, a in ipairs(c.ascendancies or {}) do asc[#asc + 1] = { name = a.name } end
	classes[#classes + 1] = { name = c.name, ascendancies = asc }
end
local sprites = {}
for file, coords in pairs(tree.spriteCoords or {}) do
	if file == "skills.webp" then sprites[file] = coords end
end
io.write(json.encode({ nodes = nodes, classes = classes, spriteCoords = sprites }, { keyorder = {} }), "\n")
