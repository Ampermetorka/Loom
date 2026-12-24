type Dims = (u32, u32);
type Result<T> = std::result::Result<T, ()>;
mod cache { pub const SPARE_SCENE_LIMIT: usize = 8; }

impl Cache {
    fn make_way(&mut self, _: Dims) {}
    fn gradient_damage(&self) -> &[()] { &[] }
}

#[derive(Default)]
struct Scene {
    inputs: Vec<(usize, u64)>,
    seed: u64,
}
impl Scene {
    fn finish(&mut self) {}
    fn clear(&mut self) { self.inputs.clear(); }
}
#[derive(Default)]
struct Renderer {
    textures: Vec<(Dims, u64, u64)>,
    serial: u64,
    fail: u64,
}
impl Renderer {
    fn new_scene_texture(&mut self, dims: Dims) -> Result<usize> {
        self.textures.push((dims,0,0));
        Ok(self.textures.len()-1)
    }
    fn sample(&self, scene: &Scene) -> u64 {
        scene.inputs.iter().fold(scene.seed, |sum,&(id,when)| {
            let (_,version,value) = self.textures[id];
            assert_eq!(version, when, "input changed while awaiting its parent");
            sum.rotate_left(11).wrapping_add(value)
        })
    }
    fn encode_offscreen(&mut self, scene: &Scene, id: &usize) -> Result<()> {
        self.serial+=1;
        if self.serial == self.fail { return Err(()); }
        assert!(!scene.inputs.iter().any(|(input,_)| input==id));
        let digest = self.sample(scene);
        let tex=&mut self.textures[*id];
        tex.1=self.serial;
        tex.2=digest;
        Ok(())
    }
}
struct Node {
    dims: Dims,
    color: Vec<Node>,
    mask: Option<Vec<Node>>,
    seed: u64,
}
impl Node {
    fn value(nodes: &[Self], mut seed:u64) -> u64 {
        for node in nodes {
            seed=seed.rotate_left(11).wrapping_add(Self::value(&node.color,node.seed));
            if let Some(mask) = &node.mask {
                seed=seed.rotate_left(11).wrapping_add(Self::value(mask,!node.seed));
            }
        }
        seed
    }
}
struct Painter {
    immediate: u32,
    cache: Cache,
    renderer: Renderer,
}
impl Painter {
    fn raster(&mut self, range: (&[Node], u64), target: Dims, order: u32) -> Result<usize> {
        let state = ();
        let size = target;
        RASTER_BODY
    }
    fn draw(&mut self, scene:&mut Scene, _: (), range: (&[Node],u64)) -> Result<()> {
        scene.seed=range.1;
        for (index,node) in range.0.iter().enumerate() {
            let owned_key = (self.immediate == 0).then(|| node.seed.to_le_bytes().to_vec());
            let order = if self.immediate==0 {index as u32+1} else {0};
            let padded = node.dims;
            let target = padded;
            let damage_start = 0;
            let content = self.raster((&node.color,node.seed),target,order)?;
            let version = self.renderer.textures[content].1;
            let mask = if let Some(m)=&node.mask {
                Some(self.raster((m,!node.seed),target,0)?)
            } else {None};
            STORE_BODY
            assert_eq!(version,self.renderer.textures[content].1);
            for texture in [Some(content),mask].into_iter().flatten() {
                let (size,when,_)=self.renderer.textures[texture];
                assert_eq!(size,target);
                scene.inputs.push((texture,when));
            }
        }
        Ok(())
    }
}

struct Rand(u64);
impl Rand {
    fn gen64(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn list(&mut self, depth:usize, left:&mut usize) -> Vec<Node> {
        let mut out=vec![];
        if depth==0 {return out}
        let n=if depth==7 {1+self.gen64()%4} else {self.gen64()%4};
        for _ in 0..n {
            if *left==0 {break}
            *left-=1;
            let dims=[(1156,580),(2314,296),(68,68),(1924,2724),(1156,580),(256,256)][self.gen64() as usize%6];
            let seed=self.gen64();
            let color=self.list(depth-1,left);
            let mask=(self.gen64()%2==0).then(|| self.list(depth-1,left));
            out.push(Node{dims,color,mask,seed});
        }
        out
    }
}
pub fn stress() {
    let mut rng=Rand(630);
    let mut painter=Painter{immediate:0,cache:Cache{
        pool_budget: budget::pool_budget(1152,576),
        layer_budget: budget::layer_budget(1152,576),
        ..Default::default()
    },renderer:Renderer::default()};
    let mut failed=0;
    let mut digest=0u64;
    let mut scene=Scene::default();
    for frame in 1..=4096 {
        let nodes=rng.list(7,&mut 48);
        painter.cache.frame=frame;
        for l in painter.cache.layers.values_mut() {l.usage.begin();}
        painter.renderer.fail=if frame%16==0 {painter.renderer.serial+1+rng.gen64()%16} else {0};
        scene.clear();
        match painter.draw(&mut scene,(),(&nodes,frame)) {
            Ok(()) => {
                let output=painter.renderer.sample(&scene);
                assert_eq!(output,Node::value(&nodes,frame));
                digest=digest.rotate_left(3)^output;
            }
            Err(()) => {failed+=1;}
        }
        assert_eq!(painter.immediate,0);
        assert!(painter.cache.recycled.is_empty());
        painter.cache.frame_end();
        let mut seen=std::collections::HashSet::new();
        let mut bytes=0;
        for (&size,items) in &painter.cache.pool {
            for &(id,_) in items {
                let id=id.unwrap();
                assert!(seen.insert(id));
                assert_eq!(size,painter.renderer.textures[id].0);
                bytes+=texture_bytes(size);
            }
        }
        assert_eq!(bytes,painter.cache.pool_bytes);
        let mut held=0;
        for layer in painter.cache.layers.values() {
            for id in [Some(layer.content),layer.mask].into_iter().flatten() {
                assert!(seen.insert(id));
                held+=texture_bytes(layer.size);
            }
        }
        assert_eq!(held,painter.cache.layer_bytes);
    }
    assert!(failed>0);
    println!("frames=4096 passes={} injected_errors={failed} digest={digest} created={}",painter.renderer.serial,painter.cache.targets);
}
