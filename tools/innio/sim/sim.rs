impl crate::Runtime{
 pub(crate) fn exercise_v13(&mut self) {
  let m=Path::new(INTERNAL);
  let file=self.root.join("state/audiobookshelf.json");
  fs::create_dir_all(file.parent().unwrap()).unwrap();
  fs::write(&file,br#"{"url":"https://demo.invalid","uid":"reader"}"#).unwrap();
  self.model.settings.music_directory=m.into();
  self.abs.index=Index::restore(&file,m);
  self.abs.ready=true;
  let mut tracks=vec![];
  let dir=folder(m,"demo").unwrap();
  for i in 1..=2 {
    let name=format!("{i:04}-file.mp3");
    let path=dir.join(&name);
    fs::write(&path, vec![i as u8;1024*1024]).unwrap();
    tracks.push(Track{id:i,path,filename:name,book:true,online:true,size:1048576,source_id:"internal".into(),duration_ms:60000,..Default::default()});
  }
  self.abs.index.books.push(Saved{tracks:tracks.clone(),id:"demo".into(),position:70000,stamp:12,dirty:true,continuing:true,chapters:vec![]});
  self.abs.index.save(&file,&mut self.ui);
  let d=self.abs.index.books[0].open();
  self.model.replace_queue(d.tracks.clone(),1).unwrap();
  self.model.book=Some(Listening::new(&d.book,&d.tracks,1.25));
  self.model.position_ms=10000;
  self.model.playback=PlaybackState::Paused;
  assert!(target(m,0).unwrap().0==m);
  let mock=Path::new("/tmp/card-id");
  fs::write(mock,"uuid:card1").unwrap();
  fs::create_dir_all("/run/y2").unwrap();
  fs::write("/run/y2/media-mount.json",br#"{"read_only":"protected"}"#).unwrap();
  self.abs.volumes.last=None;
  self.volume_tick(&file);
  assert!(self.ui.shelf.extra.card_free.contains("free"));
  fs::write("/tmp/deny","1").unwrap();
  assert!(target(m,2).is_err());
  assert_eq!(target(m,0).unwrap().0,m);
  fs::remove_file("/tmp/deny").unwrap();
  let (root,guard)=target(m,0).unwrap();
  assert_eq!(root,Path::new(SD));
  assert!(target(m,2).is_err());
  std::thread::sleep(Duration::from_secs(64));
  assert!(fs::read("/tmp/open").unwrap().len()>=4);
  drop(guard);
  assert!(writable().is_err());
  println!("PASS protected idle space, denied write, selection, 64s transfer lease renewal and release");
  let dst=folder(Path::new(SD),"demo").unwrap();
  fs::write(dst.join(&tracks[1].filename),b"another file").unwrap();
  for pass in 0..2 {
    self.ui.shelf.extra.move_requested=true;
    assert!(self.volume_tick(&file));
    assert!(self.abs.volumes.busy());
    for _ in 0..1000 {
      if !self.abs.volumes.busy(){break;}
      std::thread::sleep(Duration::from_millis(10));
      self.volume_tick(&file);
    }
    assert!(!self.abs.volumes.busy());
    if pass==0{
        assert!(tracks.iter().all(|t|t.path.exists()));
        assert!(!Index::restore(&file,m).books[0].on_sd());
        assert_eq!(fs::read(dst.join(&tracks[1].filename)).unwrap(),b"another file");
        fs::remove_file(dst.join(&tracks[1].filename)).unwrap();
        println!("PASS failed second part retained both originals and preserved conflicting file");
    }
  }
  let mut idx=Index::restore(&file,m);
  assert_eq!(idx.books.len(),1);
  assert!(idx.books[0].valid(m));
  assert_eq!(idx.books[0].position,70000);
  assert!(idx.books[0].dirty);
  assert!(tracks.iter().all(|t|!t.path.exists()));
  assert!(self.model.queue.iter().all(|t|t.source_id=="uuid:card1"));
  assert!(self.model.book.as_ref().unwrap().parts.iter().all(|p|p.starts_with(SD)));
  assert_eq!(self.model.position_ms,10000);
  println!("PASS migration and queue remap, saved position, pending sync, original cleanup");
  for val in ["","uuid:card2","uuid:card1"]{
    fs::write(mock,val).unwrap();
    idx=Index::restore(&file,m);
    idx.show(&mut self.ui,None);
    assert_eq!(idx.books.len(),1);
    assert_eq!(self.ui.abs_downloads.len(),usize::from(val=="uuid:card1"));
    assert_eq!(self.ui.abs_continue.len(),usize::from(val=="uuid:card1"));
    idx.save(&file,&mut self.ui);
  }
  self.remove_download(&file,"abs_book:demo");
  assert!(!dst.join(&tracks[0].filename).exists() && writable().is_err());
  println!("PASS deletion released write access");
  println!("PASS detached card, wrong card, original card reinserted, offline resume");
 }
}
