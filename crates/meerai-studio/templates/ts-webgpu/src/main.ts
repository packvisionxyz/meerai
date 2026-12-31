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

const container = document.getElementById('app')!;
const scene = new THREE.Scene();
scene.background = new THREE.Color(0x0e1014);
scene.fog = new THREE.FogExp2(0x0e1014, 0.045);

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

const floor = new THREE.Mesh(
  new THREE.CircleGeometry(14, 48),
  new THREE.MeshStandardMaterial({ color: 0x161a24, roughness: 0.88, metalness: 0.08 }),
);
floor.rotation.x = -Math.PI / 2;
floor.receiveShadow = true;
scene.add(floor);

const grid = new THREE.GridHelper(12, 12, 0x3b4252, 0x1f2430);
grid.position.y = 0.005;
scene.add(grid);

const hero = new THREE.Mesh(
  new THREE.IcosahedronGeometry(0.75, 1),
  new THREE.MeshStandardMaterial({ color: 0x6ea8fe, roughness: 0.35, metalness: 0.25 }),
);
hero.position.y = 0.95;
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
  hero.position.y = 0.95 + Math.sin(simTime * 2) * 0.08;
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
    };
  }
}

window.__MEERAI_STUDIO__ = { setCamera, setQuality, step, getState };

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
