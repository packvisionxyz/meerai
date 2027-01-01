import * as THREE from 'three';

type QualityTier = 'low' | 'med' | 'high';
type CameraPreset = 'hero' | 'wide' | 'closeup' | 'overhead';

const CAMERA_PRESETS: Record<CameraPreset, { pos: [number, number, number]; target: [number, number, number] }> = {
  hero: { pos: [3.2, 2.2, 4.4], target: [0, 0.75, 0] },
  wide: { pos: [7.5, 4.8, 9.0], target: [0, 0.5, 0] },
  closeup: { pos: [1.6, 1.35, 2.1], target: [0, 0.85, 0] },
  overhead: { pos: [0.1, 8.5, 2.2], target: [0, 0.4, 0] },
};

function mulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a |= 0;
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const params = new URLSearchParams(window.location.search);
const initialCam = (params.get('cam') as CameraPreset) || 'hero';
const initialQuality = (params.get('quality') as QualityTier) || 'med';
const seed = Number.parseInt(params.get('seed') || '42', 10) || 42;
const rng = mulberry32(seed);

function createProceduralNoiseTexture(size: number, contrast: number, seedOffset: number): THREE.CanvasTexture {
  const canvas = document.createElement('canvas');
  canvas.width = size;
  canvas.height = size;
  const ctx = canvas.getContext('2d')!;
  const img = ctx.createImageData(size, size);
  const localRng = mulberry32(seed + seedOffset);
  for (let i = 0; i < img.data.length; i += 4) {
    const n = Math.round(128 + (localRng() - 0.5) * contrast);
    const v = Math.max(0, Math.min(255, n));
    img.data[i] = v;
    img.data[i + 1] = v;
    img.data[i + 2] = v;
    img.data[i + 3] = 255;
  }
  ctx.putImageData(img, 0, 0);
  const tex = new THREE.CanvasTexture(canvas);
  tex.wrapS = THREE.RepeatWrapping;
  tex.wrapT = THREE.RepeatWrapping;
  tex.repeat.set(4, 4);
  return tex;
}

function createSkyGradientTexture(): THREE.CanvasTexture {
  const canvas = document.createElement('canvas');
  canvas.width = 4;
  canvas.height = 256;
  const ctx = canvas.getContext('2d')!;
  const grad = ctx.createLinearGradient(0, 0, 0, 256);
  grad.addColorStop(0.0, '#18243c');
  grad.addColorStop(0.55, '#2b3e5e');
  grad.addColorStop(1.0, '#1e2532');
  ctx.fillStyle = grad;
  ctx.fillRect(0, 0, 4, 256);
  const tex = new THREE.CanvasTexture(canvas);
  tex.colorSpace = THREE.SRGBColorSpace;
  return tex;
}

const container = document.getElementById('app')!;
const scene = new THREE.Scene();
const horizonColor = new THREE.Color(0x222c3f);
scene.background = createSkyGradientTexture();
scene.fog = new THREE.FogExp2(horizonColor.getHex(), 0.042);

const camera = new THREE.PerspectiveCamera(
  50,
  window.innerWidth / window.innerHeight,
  0.1,
  1000,
);

const renderer = new THREE.WebGLRenderer({ antialias: true });
renderer.outputColorSpace = THREE.SRGBColorSpace;
renderer.toneMapping = THREE.ACESFilmicToneMapping;
renderer.toneMappingExposure = 1.0;
renderer.shadowMap.enabled = true;
renderer.shadowMap.type = THREE.PCFSoftShadowMap;
renderer.setSize(window.innerWidth, window.innerHeight);
container.appendChild(renderer.domElement);

scene.add(new THREE.HemisphereLight(0xdce8ff, 0x262933, 0.95));

const keyLight = new THREE.DirectionalLight(0xfff5e8, 2.4);
keyLight.position.set(4.5, 7, 3.5);
keyLight.castShadow = true;
keyLight.shadow.mapSize.set(1024, 1024);
scene.add(keyLight);

const rimLight = new THREE.DirectionalLight(0x6ea8fe, 0.9);
rimLight.position.set(-4, 3, -4);
scene.add(rimLight);

const floorNoise = createProceduralNoiseTexture(128, 72, 17);
const floor = new THREE.Mesh(
  new THREE.CircleGeometry(14, 48),
  new THREE.MeshStandardMaterial({
    color: 0x263042,
    roughness: 0.85,
    metalness: 0.08,
    roughnessMap: floorNoise,
    bumpMap: floorNoise,
    bumpScale: 0.025,
  }),
);
floor.rotation.x = -Math.PI / 2;
floor.receiveShadow = true;
scene.add(floor);

const grid = new THREE.GridHelper(12, 12, 0x4b5870, 0x2d3648);
grid.position.y = 0.005;
scene.add(grid);

const contactCanvas = document.createElement('canvas');
contactCanvas.width = 64;
contactCanvas.height = 64;
const cctx = contactCanvas.getContext('2d')!;
const cgrad = cctx.createRadialGradient(32, 32, 2, 32, 32, 30);
cgrad.addColorStop(0, 'rgba(6, 10, 18, 0.58)');
cgrad.addColorStop(1, 'rgba(6, 10, 18, 0.0)');
cctx.fillStyle = cgrad;
cctx.fillRect(0, 0, 64, 64);
const contactTex = new THREE.CanvasTexture(contactCanvas);
const contactShadow = new THREE.Mesh(
  new THREE.PlaneGeometry(2.1, 2.1),
  new THREE.MeshBasicMaterial({ map: contactTex, transparent: true, depthWrite: false }),
);
contactShadow.rotation.x = -Math.PI / 2;
contactShadow.position.y = 0.008;
scene.add(contactShadow);

const heroNoise = createProceduralNoiseTexture(128, 56, 97);
const hero = new THREE.Mesh(
  new THREE.IcosahedronGeometry(0.75, 2),
  new THREE.MeshStandardMaterial({
    color: 0x6ea8fe,
    roughness: 0.42,
    metalness: 0.25,
    roughnessMap: heroNoise,
    bumpMap: heroNoise,
    bumpScale: 0.02,
  }),
);
hero.position.y = 0.75;
hero.castShadow = true;
scene.add(hero);

const accentColor = new THREE.Color().setHSL(0.55 + rng() * 0.15, 0.65, 0.62);
(hero.material as THREE.MeshStandardMaterial).color.copy(accentColor);

let activeCam: CameraPreset = CAMERA_PRESETS[initialCam] ? initialCam : 'hero';
let activeQuality: QualityTier = ['low', 'med', 'high'].includes(initialQuality)
  ? initialQuality
  : 'med';
let simTime = 0;

function setCamera(preset: CameraPreset) {
  const cfg = CAMERA_PRESETS[preset] ?? CAMERA_PRESETS.hero;
  activeCam = CAMERA_PRESETS[preset] ? preset : 'hero';
  camera.position.set(...cfg.pos);
  camera.lookAt(...cfg.target);
}

function setQuality(tier: QualityTier) {
  activeQuality = tier;
  const maxRatio = tier === 'low' ? 1 : tier === 'med' ? 1.5 : 2;
  const shadowSize = tier === 'low' ? 512 : tier === 'med' ? 1024 : 2048;
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, maxRatio));
  keyLight.shadow.mapSize.set(shadowSize, shadowSize);
  keyLight.shadow.map?.dispose();
  keyLight.shadow.map = null;
  renderer.shadowMap.enabled = tier !== 'low';
}

function step(dtSec: number) {
  const clamped = Math.min(Math.max(dtSec, 0), 0.1);
  simTime += clamped;
  hero.rotation.y = simTime * 0.6;
  hero.position.y = 0.75 + Math.abs(Math.sin(simTime * 1.8)) * 0.04;
}

function boxPayload(id: string, obj: THREE.Object3D, grounded: boolean, groundY = 0) {
  const box = new THREE.Box3().setFromObject(obj);
  return {
    id,
    min: [box.min.x, box.min.y, box.min.z],
    max: [box.max.x, box.max.y, box.max.z],
    grounded,
    groundY,
  };
}

function inspectScene() {
  return {
    viewport: { width: window.innerWidth, height: window.innerHeight },
    drawCalls: renderer.info.render.calls,
    triangles: renderer.info.render.triangles,
    hudRects: [],
    entities: [
      boxPayload('hero', hero, true, 0),
    ],
  };
}

function getState() {
  return {
    camera: activeCam,
    quality: activeQuality,
    seed,
    timeSec: simTime,
    drawCalls: renderer.info.render.calls,
    triangles: renderer.info.render.triangles,
  };
}

declare global {
  interface Window {
    __MEERAI_STUDIO__: {
      setCamera: (preset: CameraPreset) => void;
      setQuality: (tier: QualityTier) => void;
      step: (dtSec: number) => void;
      getState: () => ReturnType<typeof getState>;
      inspectScene: () => ReturnType<typeof inspectScene>;
    };
  }
}

window.__MEERAI_STUDIO__ = { setCamera, setQuality, step, getState, inspectScene };

setCamera(activeCam);
setQuality(activeQuality);

window.addEventListener('resize', () => {
  camera.aspect = window.innerWidth / window.innerHeight;
  camera.updateProjectionMatrix();
  renderer.setSize(window.innerWidth, window.innerHeight);
});

let lastMs = performance.now();
function animate(nowMs: number) {
  requestAnimationFrame(animate);
  step((nowMs - lastMs) / 1000);
  lastMs = nowMs;
  renderer.render(scene, camera);
}
requestAnimationFrame(animate);
