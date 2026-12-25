class Pick extends AudioWorkletProcessor {
  constructor({processorOptions:{module,bpm,division,threshold}}){
    super()
    this.engine=new WebAssembly.Instance(module).exports
    this.engine.init(bpm,division,threshold)
    this.buffer=new Float32Array(this.engine.memory.buffer,this.engine.input(),128)
  }
  process(inputs){
    const samples=inputs[0][0]
    if(samples){
      this.buffer.set(samples)
      if(this.engine.detect(currentTime))this.port.postMessage(currentTime)
    }
    return true
  }
}
registerProcessor('pick',Pick)
