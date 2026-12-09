-- wrk script: counts status codes and body sizes per thread, optional cache-busting
-- query string (env BUST=1), prints one machine-readable line in done().
local threads = {}
local bust = os.getenv("BUST") == "1"
local counter = 0
local tid = 0

function setup(thread)
  tid = tid + 1
  thread:set("tid", tid)
  table.insert(threads, thread)
end

function init(args)
  ok = 0
  bad = 0
  minb = 1e12
  maxb = 0
  counter = 0
  -- Distinct URLs across runs and threads (else a later run hits the page cache).
  math.randomseed(os.time() + tid * 7919)
end

function request()
  if bust then
    counter = counter + 1
    local sep = string.find(wrk.path, "?", 1, true) and "&" or "?"
    return wrk.format(nil, wrk.path .. sep .. "nocache=" .. tid .. "-" .. counter .. "-" .. math.random(1, 1e9))
  end
  return wrk.format()
end

function response(status, headers, body)
  if status == 200 then ok = ok + 1 else bad = bad + 1 end
  local n = #body
  if n < minb then minb = n end
  if n > maxb then maxb = n end
end

function done(summary, latency, requests)
  local o, b, mn, mx = 0, 0, 1e12, 0
  for _, t in ipairs(threads) do
    o = o + t:get("ok")
    b = b + t:get("bad")
    local tmn, tmx = t:get("minb"), t:get("maxb")
    if tmn < mn then mn = tmn end
    if tmx > mx then mx = tmx end
  end
  io.write(string.format("RESULT reqs=%d dur_s=%.2f rps=%.1f p50_ms=%.2f p95_ms=%.2f p99_ms=%.2f ok=%d non200=%d sockerr=%d minbytes=%d maxbytes=%d\n",
    summary.requests, summary.duration / 1e6, summary.requests / (summary.duration / 1e6),
    latency:percentile(50) / 1000, latency:percentile(95) / 1000, latency:percentile(99) / 1000,
    o, b, summary.errors.connect + summary.errors.read + summary.errors.write + summary.errors.timeout,
    mn, mx))
end
