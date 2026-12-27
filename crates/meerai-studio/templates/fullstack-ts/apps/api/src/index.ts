import type { HealthResponse } from '@{{package_name}}/shared';

const port = Number.parseInt(process.env.PORT ?? '8787', 10) || 8787;

const corsHeaders = {
  'Access-Control-Allow-Origin': '*',
  'Access-Control-Allow-Methods': 'GET,POST,PUT,PATCH,DELETE,OPTIONS',
  'Access-Control-Allow-Headers': 'Content-Type,Authorization',
};

export function handleRequest(req: Request): Response {
  const url = new URL(req.url);
  if (req.method === 'OPTIONS') {
    return new Response(null, { status: 204, headers: corsHeaders });
  }
  if (req.method === 'GET' && url.pathname === '/api/health') {
    const body: HealthResponse = {
      status: 'ok',
      service: '{{package_name}}',
      timestamp: new Date().toISOString(),
    };
    return Response.json(body, { headers: corsHeaders });
  }
  return Response.json(
    { error: 'not_found', message: `No route for ${req.method} ${url.pathname}` },
    { status: 404, headers: corsHeaders },
  );
}

if (import.meta.main) {
  Bun.serve({
    port,
    fetch: handleRequest,
  });
  console.log(`API listening on http://127.0.0.1:${port}`);
}
