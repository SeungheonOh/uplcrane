(program 1.1.0
  [(lam z
    [(lam libc
      [(lam cFopen
        [(lam cFseek
          [(lam cFtell
            [(lam cFread
              [(lam cFclose
                [(lam cWrite
                  [(lam cRead
                    [(lam cGetenv
                      [(lam hdrPtr
                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) hdrPtr] (con integer 0)]] (delay (con unit ()))]
                            (delay
                              [(lam maxGen
                                [(lam wtePtr
                                  [(lam wteScalePtr
                                    [(lam wpePtr
                                      [(lam lnfWPtr
                                        [(lam lnfBPtr
                                          [(lam tokOffPtr
                                            [(lam tokLenPtr
                                              [(lam tokStrPtr
                                                [(lam layersBasePtr
                                                  [(lam layerStride
                                                    [(lam xBuf
                                                      [(lam xbBuf
                                                        [(lam qkvBuf
                                                          [(lam attBuf
                                                            [(lam hbBuf
                                                              [(lam scoresBuf
                                                                [(lam kCache
                                                                  [(lam vCache
                                                                    [(lam lineBuf
                                                                      [(lam promptToksBuf
                                                                        [(lam isqrt
                                                                          [(lam expQ12
                                                                            [(lam geluQ12
                                                                              [(lam layerNorm
                                                                                [(lam matvec
                                                                                  [(lam attnHeads
                                                                                    [(lam forward
                                                                                      [(lam printTok
                                                                                        [(lam readLine
                                                                                          [(lam tokenize
                                                                                            [(lam _run
                                                                                              [(lam _fhdr
                                                                                                [(lam _f_xBuf
                                                                                                  [(lam _f_xbBuf
                                                                                                    [(lam _f_qkvBuf
                                                                                                      [(lam _f_attBuf
                                                                                                        [(lam _f_hbBuf
                                                                                                          [(lam _f_scoresBuf
                                                                                                            [(lam _f_kCache
                                                                                                              [(lam _f_vCache
                                                                                                                [(lam _f_lineBuf
                                                                                                                  [(lam _f_promptToksBuf (con unit ())) [(builtin ffiFree) promptToksBuf]])
                                                                                                                [(builtin ffiFree) lineBuf]])
                                                                                                              [(builtin ffiFree) vCache]])
                                                                                                            [(builtin ffiFree) kCache]])
                                                                                                          [(builtin ffiFree) scoresBuf]])
                                                                                                        [(builtin ffiFree) hbBuf]])
                                                                                                      [(builtin ffiFree) attBuf]])
                                                                                                    [(builtin ffiFree) qkvBuf]])
                                                                                                  [(builtin ffiFree) xbBuf]])
                                                                                                [(builtin ffiFree) xBuf]])
                                                                                              [(builtin ffiFree) hdrPtr]])
                                                                                            [[z
                                                                                              (lam rpL
                                                                                                (lam rIter
                                                                                                  [(lam _pr
                                                                                                    [(lam lineLen
                                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) lineLen] (con integer 0)]]
                                                                                                          (delay
                                                                                                            [(lam _rnl
                                                                                                              (con unit ()))
                                                                                                            [[[(builtin ffiCall) cWrite] (con string "ipl->l")]
                                                                                                              [[(force (builtin mkCons)) [(builtin iData) (con integer 1)]]
                                                                                                                [[(force (builtin mkCons)) [(builtin bData) (con bytestring #0a)]]
                                                                                                                  [[(force (builtin mkCons)) [(builtin iData) (con integer 1)]] (con (list data) [])]]]]])]
                                                                                                          (delay
                                                                                                            (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) lineLen] (con integer 0)]]
                                                                                                                (delay [rpL [[(builtin addInteger) rIter] (con integer 1)]])]
                                                                                                                (delay
                                                                                                                  [(lam nPrompt
                                                                                                                    [(lam _rop
                                                                                                                      [rpL [[(builtin addInteger) rIter] (con integer 1)]])
                                                                                                                    [(lam firstGenTok
                                                                                                                      [(lam _genLoop
                                                                                                                        [(lam _nl
                                                                                                                          (con unit ()))
                                                                                                                        [[[(builtin ffiCall) cWrite] (con string "ipl->l")]
                                                                                                                          [[(force (builtin mkCons)) [(builtin iData) (con integer 1)]]
                                                                                                                            [[(force (builtin mkCons)) [(builtin bData) (con bytestring #0a)]]
                                                                                                                              [[(force (builtin mkCons)) [(builtin iData) (con integer 1)]] (con (list data) [])]]]]])
                                                                                                                      [[[[z
                                                                                                                        (lam gnL
                                                                                                                          (lam step
                                                                                                                            (lam tok
                                                                                                                              (lam pos
                                                                                                                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanEqualsInteger) maxGen] step]] (delay (con unit ()))]
                                                                                                                                    (delay
                                                                                                                                      [(lam _pg
                                                                                                                                        (force [[[(force (builtin ifThenElse))
                                                                                                                                            [[(builtin lessThanEqualsInteger) (con integer 255)] pos]] (delay (con unit ()))]
                                                                                                                                            (delay
                                                                                                                                              [[[gnL [[(builtin addInteger) step] (con integer 1)]] [[forward tok] pos]] [[(builtin addInteger) pos] (con integer 1)]])]))
                                                                                                                                      [printTok tok]])])))))] (con integer 0)] firstGenTok] nPrompt]])
                                                                                                                    [[[z
                                                                                                                      (lam pfL
                                                                                                                        (lam pos
                                                                                                                          (lam pred
                                                                                                                            (force [[[(force (builtin ifThenElse)) [[(builtin lessThanEqualsInteger) nPrompt] pos]] (delay pred)]
                                                                                                                                (delay
                                                                                                                                  [(lam curTok
                                                                                                                                    [(lam _pt
                                                                                                                                      [[pfL [[(builtin addInteger) pos] (con integer 1)]] [[forward curTok] pos]])
                                                                                                                                    [printTok curTok]])
                                                                                                                                  [[(builtin ffiLoad32) promptToksBuf] pos]])]))))] (con integer 0)] (con integer 0)]]])
                                                                                                                  [tokenize lineLen]])]))]))
                                                                                                    [readLine (con unit ())]])
                                                                                                  [[[(builtin ffiCall) cWrite] (con string "ipl->l")]
                                                                                                    [[(force (builtin mkCons)) [(builtin iData) (con integer 1)]]
                                                                                                      [[(force (builtin mkCons)) [(builtin bData) (con bytestring #3e20)]]
                                                                                                        [[(force (builtin mkCons)) [(builtin iData) (con integer 2)]] (con (list data) [])]]]]]))] (con integer 0)]])
                                                                                          (lam tkLen
                                                                                            [[[z
                                                                                              (lam tpL
                                                                                                (lam tpos
                                                                                                  (lam ntoks
                                                                                                    (force [[[(force (builtin ifThenElse))
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanEqualsInteger) tkLen] tpos]] (delay (con bool True))]
                                                                                                            (delay [[(builtin lessThanEqualsInteger) (con integer 255)] ntoks])])] (delay ntoks)]
                                                                                                        (delay
                                                                                                          [(lam firstB
                                                                                                            [(lam bestTok
                                                                                                              [(lam winLen
                                                                                                                [(lam _stk
                                                                                                                  [[tpL [[(builtin addInteger) tpos] winLen]] [[(builtin addInteger) ntoks] (con integer 1)]])
                                                                                                                [[[(builtin ffiStore32) promptToksBuf] ntoks] bestTok]])
                                                                                                              [[(builtin ffiLoad32) tokLenPtr] bestTok]])
                                                                                                            [[[[z
                                                                                                              (lam tsL
                                                                                                                (lam vid
                                                                                                                  (lam btok
                                                                                                                    (lam blen
                                                                                                                      (force [[[(force (builtin ifThenElse))
                                                                                                                          [[(builtin lessThanEqualsInteger) (con integer 50257)] vid]] (delay btok)]
                                                                                                                          (delay
                                                                                                                            [(lam vlen
                                                                                                                              (force [[[(force (builtin ifThenElse))
                                                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) blen] vlen]]
                                                                                                                                      (delay
                                                                                                                                        [[(builtin lessThanEqualsInteger) [[(builtin addInteger) tpos] vlen]] tkLen])] (delay (con bool False))])]
                                                                                                                                  (delay
                                                                                                                                    [(lam voff
                                                                                                                                      (force [[[(force (builtin ifThenElse))
                                                                                                                                          [[(builtin equalsInteger) [[(builtin ffiLoadI8) tokStrPtr] voff]] firstB]]
                                                                                                                                          (delay
                                                                                                                                            [(lam matched
                                                                                                                                              (force [[[(force (builtin ifThenElse)) matched]
                                                                                                                                                  (delay [[[tsL [[(builtin addInteger) vid] (con integer 1)]] vid] vlen])]
                                                                                                                                                  (delay [[[tsL [[(builtin addInteger) vid] (con integer 1)]] btok] blen])]))
                                                                                                                                            [[z
                                                                                                                                              (lam mtL
                                                                                                                                                (lam mj
                                                                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanEqualsInteger) vlen] mj]] (delay (con bool True))]
                                                                                                                                                      (delay
                                                                                                                                                        (force [[[(force (builtin ifThenElse))
                                                                                                                                                            [[(builtin equalsInteger)
                                                                                                                                                              [[(builtin ffiLoadI8) lineBuf] [[(builtin addInteger) tpos] mj]]]
                                                                                                                                                              [[(builtin ffiLoadI8) tokStrPtr] [[(builtin addInteger) voff] mj]]]]
                                                                                                                                                            (delay [mtL [[(builtin addInteger) mj] (con integer 1)]])] (delay (con bool False))]))])))] (con integer 1)]])]
                                                                                                                                          (delay [[[tsL [[(builtin addInteger) vid] (con integer 1)]] btok] blen])]))
                                                                                                                                    [[(builtin ffiLoad32) tokOffPtr] vid]])]
                                                                                                                                  (delay [[[tsL [[(builtin addInteger) vid] (con integer 1)]] btok] blen])]))
                                                                                                                            [[(builtin ffiLoad32) tokLenPtr] vid]])])))))] (con integer 0)] (con integer 0)] (con integer 0)]])
                                                                                                          [[(builtin ffiLoadI8) lineBuf] tpos]])]))))] (con integer 0)] (con integer 0)])])
                                                                                        (lam _rl
                                                                                          [[z
                                                                                            (lam rdL
                                                                                              (lam ri
                                                                                                (force [[[(force (builtin ifThenElse))
                                                                                                    [[(builtin lessThanEqualsInteger) (con integer 510)] ri]] (delay ri)]
                                                                                                    (delay
                                                                                                      [(lam rbytes
                                                                                                        (force [[[(force (builtin ifThenElse))
                                                                                                            [[(builtin lessThanEqualsInteger) rbytes] (con integer 0)]]
                                                                                                            (delay
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) ri] (con integer 0)]] (delay (con integer -1))] (delay ri)]))]
                                                                                                            (delay
                                                                                                              [(lam ch
                                                                                                                (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) ch] (con integer 10)]] (delay ri)]
                                                                                                                    (delay
                                                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) ch] (con integer 13)]] (delay [rdL ri])]
                                                                                                                          (delay [rdL [[(builtin addInteger) ri] (con integer 1)]])]))]))
                                                                                                              [[(builtin ffiLoadI8) lineBuf] ri]])]))
                                                                                                      [(builtin unIData)
                                                                                                        [[[(builtin ffiCall) cRead] (con string "ipl->l")]
                                                                                                          [[(force (builtin mkCons)) [(builtin iData) (con integer 0)]]
                                                                                                            [[(force (builtin mkCons)) [(builtin iData) [[(builtin addInteger) lineBuf] ri]]]
                                                                                                              [[(force (builtin mkCons)) [(builtin iData) (con integer 1)]] (con (list data) [])]]]]]])])))] (con integer 0)])])
                                                                                      (lam ptok
                                                                                        [(lam ptOff
                                                                                          [(lam ptLen
                                                                                            [[[(builtin ffiCall) cWrite] (con string "ipl->l")]
                                                                                              [[(force (builtin mkCons)) [(builtin iData) (con integer 1)]]
                                                                                                [[(force (builtin mkCons))
                                                                                                  [(builtin iData) [[(builtin addInteger) tokStrPtr] ptOff]]]
                                                                                                  [[(force (builtin mkCons)) [(builtin iData) ptLen]] (con (list data) [])]]]])
                                                                                          [[(builtin ffiLoad32) tokLenPtr] ptok]])
                                                                                        [[(builtin ffiLoad32) tokOffPtr] ptok]])])
                                                                                    (lam fwTok
                                                                                      (lam fwPos
                                                                                        [(lam wteTokOff
                                                                                          [(lam wteSc
                                                                                            [(lam wpeTokOff
                                                                                              [(lam _emb
                                                                                                [(lam _layers
                                                                                                  [(lam _lnf
                                                                                                    [[[[[z
                                                                                                      (lam lmL
                                                                                                        (lam tok
                                                                                                          (lam wOff
                                                                                                            (lam bestTok
                                                                                                              (lam bestLogit
                                                                                                                (force [[[(force (builtin ifThenElse))
                                                                                                                    [[(builtin lessThanEqualsInteger) (con integer 50257)] tok]] (delay bestTok)]
                                                                                                                    (delay
                                                                                                                      [(lam lmAcc
                                                                                                                        [(lam logit
                                                                                                                          [(lam better
                                                                                                                            [(lam nBest
                                                                                                                              [(lam nLog
                                                                                                                                [[[[lmL [[(builtin addInteger) tok] (con integer 1)]] [[(builtin addInteger) wOff] (con integer 768)]] nBest] nLog])
                                                                                                                              (force [[[(force (builtin ifThenElse)) better] (delay logit)] (delay bestLogit)])])
                                                                                                                            (force [[[(force (builtin ifThenElse)) better] (delay tok)] (delay bestTok)])])
                                                                                                                          [[(builtin lessThanInteger) bestLogit] logit]])
                                                                                                                        [[(builtin quotientInteger)
                                                                                                                          [[(builtin multiplyInteger) lmAcc] [[(builtin ffiLoad32) wteScalePtr] tok]]] (con integer 16777216)]])
                                                                                                                      [[[z
                                                                                                                        (lam lmDot
                                                                                                                          (lam c
                                                                                                                            (lam acc
                                                                                                                              (force [[[(force (builtin ifThenElse))
                                                                                                                                  [[(builtin lessThanEqualsInteger) (con integer 768)] c]] (delay acc)]
                                                                                                                                  (delay
                                                                                                                                    [(lam c1
                                                                                                                                      [(lam c2
                                                                                                                                        [(lam c3
                                                                                                                                          [(lam p0
                                                                                                                                            [(lam p1
                                                                                                                                              [(lam p2
                                                                                                                                                [(lam p3
                                                                                                                                                  [(lam d4
                                                                                                                                                    [[lmDot [[(builtin addInteger) c] (con integer 4)]] [[(builtin addInteger) acc] d4]])
                                                                                                                                                  [[(builtin addInteger) [[(builtin addInteger) p0] p1]] [[(builtin addInteger) p2] p3]]])
                                                                                                                                                [[(builtin multiplyInteger)
                                                                                                                                                  [[(builtin ffiLoadI8) [[(builtin addInteger) wtePtr] wOff]] c3]] [[(builtin ffiLoad32) xbBuf] c3]]])
                                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                                [[(builtin ffiLoadI8) [[(builtin addInteger) wtePtr] wOff]] c2]] [[(builtin ffiLoad32) xbBuf] c2]]])
                                                                                                                                            [[(builtin multiplyInteger)
                                                                                                                                              [[(builtin ffiLoadI8) [[(builtin addInteger) wtePtr] wOff]] c1]] [[(builtin ffiLoad32) xbBuf] c1]]])
                                                                                                                                          [[(builtin multiplyInteger)
                                                                                                                                            [[(builtin ffiLoadI8) [[(builtin addInteger) wtePtr] wOff]] c]] [[(builtin ffiLoad32) xbBuf] c]]])
                                                                                                                                        [[(builtin addInteger) c] (con integer 3)]])
                                                                                                                                      [[(builtin addInteger) c] (con integer 2)]])
                                                                                                                                    [[(builtin addInteger) c] (con integer 1)]])]))))] (con integer 0)] (con integer 0)]])]))))))] (con integer 0)] (con integer 0)] (con integer 0)] (con integer -1000000000)])
                                                                                                  [[[[layerNorm xbBuf] xBuf] lnfWPtr] lnfBPtr]])
                                                                                                [[[z
                                                                                                  (lam layL
                                                                                                    (lam l
                                                                                                      (lam lOff
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanEqualsInteger) (con integer 12)] l]] (delay (con unit ()))]
                                                                                                            (delay
                                                                                                              [(lam lBase
                                                                                                                [(lam ln1W
                                                                                                                  [(lam ln1B
                                                                                                                    [(lam attnW
                                                                                                                      [(lam attnS
                                                                                                                        [(lam attnB
                                                                                                                          [(lam projW
                                                                                                                            [(lam projS
                                                                                                                              [(lam projB
                                                                                                                                [(lam ln2W
                                                                                                                                  [(lam ln2B
                                                                                                                                    [(lam fcW
                                                                                                                                      [(lam fcS
                                                                                                                                        [(lam fcB
                                                                                                                                          [(lam mlpW
                                                                                                                                            [(lam mlpS
                                                                                                                                              [(lam mlpB
                                                                                                                                                [(lam kvLayerOff
                                                                                                                                                  [(lam kvDstOff
                                                                                                                                                    [(lam _ln1
                                                                                                                                                      [(lam _qkv
                                                                                                                                                        [(lam _cpKV
                                                                                                                                                          [(lam _att
                                                                                                                                                            [(lam _aprj
                                                                                                                                                              [(lam _ln2
                                                                                                                                                                [(lam _fc
                                                                                                                                                                  [(lam _gelu
                                                                                                                                                                    [(lam _mlp
                                                                                                                                                                      [[layL [[(builtin addInteger) l] (con integer 1)]] [[(builtin addInteger) lOff] layerStride]])
                                                                                                                                                                    [[[[[[[[matvec xBuf] hbBuf] mlpW] mlpS] mlpB] (con integer 768)] (con integer 3072)] (con integer 1)]])
                                                                                                                                                                  [[z
                                                                                                                                                                    (lam glL
                                                                                                                                                                      (lam c
                                                                                                                                                                        (force [[[(force (builtin ifThenElse))
                                                                                                                                                                            [[(builtin lessThanEqualsInteger) (con integer 3072)] c]] (delay (con unit ()))]
                                                                                                                                                                            (delay
                                                                                                                                                                              [(lam _gls
                                                                                                                                                                                [glL [[(builtin addInteger) c] (con integer 1)]])
                                                                                                                                                                              [[[(builtin ffiStore32) hbBuf] c] [geluQ12 [[(builtin ffiLoad32) hbBuf] c]]]])])))] (con integer 0)]])
                                                                                                                                                                [[[[[[[[matvec hbBuf] xbBuf] fcW] fcS] fcB] (con integer 3072)] (con integer 768)] (con integer 0)]])
                                                                                                                                                              [[[[layerNorm xbBuf] xBuf] ln2W] ln2B]])
                                                                                                                                                            [[[[[[[[matvec xBuf] attBuf] projW] projS] projB] (con integer 768)] (con integer 768)] (con integer 1)]])
                                                                                                                                                          [[attnHeads fwPos] kvLayerOff]])
                                                                                                                                                        [[z
                                                                                                                                                          (lam ckv
                                                                                                                                                            (lam c
                                                                                                                                                              (force [[[(force (builtin ifThenElse))
                                                                                                                                                                  [[(builtin lessThanEqualsInteger) (con integer 768)] c]] (delay (con unit ()))]
                                                                                                                                                                  (delay
                                                                                                                                                                    [(lam _ck
                                                                                                                                                                      [(lam _cv
                                                                                                                                                                        [ckv [[(builtin addInteger) c] (con integer 1)]])
                                                                                                                                                                      [[[(builtin ffiStore32) vCache] [[(builtin addInteger) kvDstOff] c]]
                                                                                                                                                                        [[(builtin ffiLoad32) qkvBuf] [[(builtin addInteger) c] (con integer 1536)]]]])
                                                                                                                                                                    [[[(builtin ffiStore32) kCache] [[(builtin addInteger) kvDstOff] c]]
                                                                                                                                                                      [[(builtin ffiLoad32) qkvBuf] [[(builtin addInteger) c] (con integer 768)]]]])])))] (con integer 0)]])
                                                                                                                                                      [[[[[[[[matvec qkvBuf] xbBuf] attnW] attnS] attnB] (con integer 2304)] (con integer 768)] (con integer 0)]])
                                                                                                                                                    [[[[layerNorm xbBuf] xBuf] ln1W] ln1B]])
                                                                                                                                                  [[(builtin addInteger) kvLayerOff] [[(builtin multiplyInteger) fwPos] (con integer 768)]]])
                                                                                                                                                [[(builtin multiplyInteger) l] (con integer 196608)]])
                                                                                                                                              [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 25)]]])
                                                                                                                                            [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 24)]]])
                                                                                                                                          [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 23)]]])
                                                                                                                                        [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 22)]]])
                                                                                                                                      [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 21)]]])
                                                                                                                                    [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 20)]]])
                                                                                                                                  [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 19)]]])
                                                                                                                                [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 18)]]])
                                                                                                                              [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 17)]]])
                                                                                                                            [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 16)]]])
                                                                                                                          [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 15)]]])
                                                                                                                        [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 14)]]])
                                                                                                                      [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 13)]]])
                                                                                                                    [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 12)]]])
                                                                                                                  [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 11)]]])
                                                                                                                [[(builtin addInteger) lBase] [[(builtin ffiLoad32) hdrPtr] (con integer 10)]]])
                                                                                                              [[(builtin addInteger) layersBasePtr] lOff]])]))))] (con integer 0)] (con integer 0)]])
                                                                                              [[z
                                                                                                (lam embL
                                                                                                  (lam c
                                                                                                    (force [[[(force (builtin ifThenElse))
                                                                                                        [[(builtin lessThanEqualsInteger) (con integer 768)] c]] (delay (con unit ()))]
                                                                                                        (delay
                                                                                                          [(lam eVal
                                                                                                            [(lam _es
                                                                                                              [embL [[(builtin addInteger) c] (con integer 1)]])
                                                                                                            [[[(builtin ffiStore32) xBuf] c] eVal]])
                                                                                                          [[(builtin addInteger)
                                                                                                            [[(builtin quotientInteger)
                                                                                                              [[(builtin multiplyInteger)
                                                                                                                [[(builtin multiplyInteger)
                                                                                                                  [[(builtin ffiLoadI8) wtePtr] [[(builtin addInteger) wteTokOff] c]]] (con integer 4096)]] wteSc]] (con integer 16777216)]]
                                                                                                            [[(builtin ffiLoad32) wpePtr] [[(builtin addInteger) wpeTokOff] c]]]])])))] (con integer 0)]])
                                                                                            [[(builtin multiplyInteger) fwPos] (con integer 768)]])
                                                                                          [[(builtin ffiLoad32) wteScalePtr] fwTok]])
                                                                                        [[(builtin multiplyInteger) fwTok] (con integer 768)]]))])
                                                                                  (lam atPos
                                                                                    (lam atLayerOff
                                                                                      [[z
                                                                                        (lam hdL
                                                                                          (lam h
                                                                                            (force [[[(force (builtin ifThenElse)) [[(builtin lessThanEqualsInteger) (con integer 12)] h]] (delay (con unit ()))]
                                                                                                (delay
                                                                                                  [(lam hOff
                                                                                                    [(lam maxS
                                                                                                      [(lam sumE
                                                                                                        [(lam _normSc
                                                                                                          [(lam _valOut
                                                                                                            [hdL [[(builtin addInteger) h] (con integer 1)]])
                                                                                                          [[z
                                                                                                            (lam voL
                                                                                                              (lam i
                                                                                                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanEqualsInteger) (con integer 64)] i]] (delay (con unit ()))]
                                                                                                                    (delay
                                                                                                                      [(lam vBase
                                                                                                                        [(lam vAcc
                                                                                                                          [(lam _vos
                                                                                                                            [voL [[(builtin addInteger) i] (con integer 1)]])
                                                                                                                          [[[(builtin ffiStore32) attBuf] [[(builtin addInteger) hOff] i]] [[(builtin quotientInteger) vAcc] (con integer 4096)]]])
                                                                                                                        [[[z
                                                                                                                          (lam vsL
                                                                                                                            (lam t
                                                                                                                              (lam acc
                                                                                                                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) atPos] t]] (delay acc)]
                                                                                                                                    (delay
                                                                                                                                      [(lam vw
                                                                                                                                        [[vsL [[(builtin addInteger) t] (con integer 1)]] [[(builtin addInteger) acc] vw]])
                                                                                                                                      [[(builtin multiplyInteger) [[(builtin ffiLoad32) scoresBuf] t]]
                                                                                                                                        [[(builtin ffiLoad32) vCache]
                                                                                                                                          [[(builtin addInteger) vBase] [[(builtin multiplyInteger) t] (con integer 768)]]]]])]))))] (con integer 0)] (con integer 0)]])
                                                                                                                      [[(builtin addInteger) atLayerOff] [[(builtin addInteger) hOff] i]]])])))] (con integer 0)]])
                                                                                                        [[z
                                                                                                          (lam nrL
                                                                                                            (lam t
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) atPos] t]] (delay (con unit ()))]
                                                                                                                  (delay
                                                                                                                    [(lam _nrs
                                                                                                                      [nrL [[(builtin addInteger) t] (con integer 1)]])
                                                                                                                    [[[(builtin ffiStore32) scoresBuf] t]
                                                                                                                      [[(builtin quotientInteger)
                                                                                                                        [[(builtin multiplyInteger) [[(builtin ffiLoad32) scoresBuf] t]] (con integer 4096)]] sumE]]])])))] (con integer 0)]])
                                                                                                      [[[z
                                                                                                        (lam exL
                                                                                                          (lam t
                                                                                                            (lam sacc
                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) atPos] t]] (delay sacc)]
                                                                                                                  (delay
                                                                                                                    [(lam ev
                                                                                                                      [(lam _exs
                                                                                                                        [[exL [[(builtin addInteger) t] (con integer 1)]] [[(builtin addInteger) sacc] ev]])
                                                                                                                      [[[(builtin ffiStore32) scoresBuf] t] ev]])
                                                                                                                    [expQ12 [[(builtin subtractInteger) [[(builtin ffiLoad32) scoresBuf] t]] maxS]]])]))))] (con integer 0)] (con integer 0)]])
                                                                                                    [[[z
                                                                                                      (lam scL
                                                                                                        (lam t
                                                                                                          (lam mx
                                                                                                            (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) atPos] t]] (delay mx)]
                                                                                                                (delay
                                                                                                                  [(lam ktBase
                                                                                                                    [(lam qkAcc
                                                                                                                      [(lam sc
                                                                                                                        [(lam nmx
                                                                                                                          [(lam _scs
                                                                                                                            [[scL [[(builtin addInteger) t] (con integer 1)]] nmx])
                                                                                                                          [[[(builtin ffiStore32) scoresBuf] t] sc]])
                                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) t] (con integer 0)]] (delay sc)]
                                                                                                                            (delay
                                                                                                                              (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) mx] sc]] (delay sc)] (delay mx)]))])])
                                                                                                                      [[(builtin quotientInteger) qkAcc] (con integer 32768)]])
                                                                                                                    [[[z
                                                                                                                      (lam qkDot
                                                                                                                        (lam i
                                                                                                                          (lam acc
                                                                                                                            (force [[[(force (builtin ifThenElse)) [[(builtin lessThanEqualsInteger) (con integer 64)] i]] (delay acc)]
                                                                                                                                (delay
                                                                                                                                  [(lam i1
                                                                                                                                    [(lam i2
                                                                                                                                      [(lam i3
                                                                                                                                        [(lam qh
                                                                                                                                          [(lam kh
                                                                                                                                            [(lam q0
                                                                                                                                              [(lam q1
                                                                                                                                                [(lam q2
                                                                                                                                                  [(lam q3
                                                                                                                                                    [[qkDot [[(builtin addInteger) i] (con integer 4)]]
                                                                                                                                                      [[(builtin addInteger) acc]
                                                                                                                                                        [[(builtin addInteger) [[(builtin addInteger) q0] q1]] [[(builtin addInteger) q2] q3]]]])
                                                                                                                                                  [[(builtin multiplyInteger)
                                                                                                                                                    [[(builtin ffiLoad32) qkvBuf] [[(builtin addInteger) qh] (con integer 3)]]]
                                                                                                                                                    [[(builtin ffiLoad32) kCache] [[(builtin addInteger) kh] (con integer 3)]]]])
                                                                                                                                                [[(builtin multiplyInteger)
                                                                                                                                                  [[(builtin ffiLoad32) qkvBuf] [[(builtin addInteger) qh] (con integer 2)]]]
                                                                                                                                                  [[(builtin ffiLoad32) kCache] [[(builtin addInteger) kh] (con integer 2)]]]])
                                                                                                                                              [[(builtin multiplyInteger)
                                                                                                                                                [[(builtin ffiLoad32) qkvBuf] [[(builtin addInteger) qh] (con integer 1)]]]
                                                                                                                                                [[(builtin ffiLoad32) kCache] [[(builtin addInteger) kh] (con integer 1)]]]])
                                                                                                                                            [[(builtin multiplyInteger) [[(builtin ffiLoad32) qkvBuf] qh]] [[(builtin ffiLoad32) kCache] kh]]])
                                                                                                                                          [[(builtin addInteger) ktBase] i]])
                                                                                                                                        [[(builtin addInteger) hOff] i]])
                                                                                                                                      [[(builtin addInteger) i] (con integer 3)]])
                                                                                                                                    [[(builtin addInteger) i] (con integer 2)]])
                                                                                                                                  [[(builtin addInteger) i] (con integer 1)]])]))))] (con integer 0)] (con integer 0)]])
                                                                                                                  [[(builtin addInteger) atLayerOff]
                                                                                                                    [[(builtin addInteger) [[(builtin multiplyInteger) t] (con integer 768)]] hOff]]])]))))] (con integer 0)] (con integer -1000000000)]])
                                                                                                  [[(builtin multiplyInteger) h] (con integer 64)]])])))] (con integer 0)]))])
                                                                                (lam mvOut
                                                                                  (lam mvX
                                                                                    (lam mvW
                                                                                      (lam mvS
                                                                                        (lam mvB
                                                                                          (lam mvOutDim
                                                                                            (lam mvInDim
                                                                                              (lam mvRes
                                                                                                [[[z
                                                                                                  (lam mvRow
                                                                                                    (lam o
                                                                                                      (lam wRow
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanEqualsInteger) mvOutDim] o]] (delay (con unit ()))]
                                                                                                            (delay
                                                                                                              [(lam dotAcc
                                                                                                                [(lam scaled
                                                                                                                  [(lam finalY
                                                                                                                    [(lam _mvs
                                                                                                                      [[mvRow [[(builtin addInteger) o] (con integer 1)]] [[(builtin addInteger) wRow] mvInDim]])
                                                                                                                    [[[(builtin ffiStore32) mvOut] o] finalY]])
                                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) mvRes] (con integer 0)]] (delay scaled)]
                                                                                                                      (delay [[(builtin addInteger) [[(builtin ffiLoad32) mvOut] o]] scaled])])])
                                                                                                                [[(builtin addInteger)
                                                                                                                  [[(builtin quotientInteger)
                                                                                                                    [[(builtin multiplyInteger) dotAcc] [[(builtin ffiLoad32) mvS] o]]] (con integer 16777216)]] [[(builtin ffiLoad32) mvB] o]]])
                                                                                                              [[[z
                                                                                                                (lam mvDot
                                                                                                                  (lam c
                                                                                                                    (lam acc
                                                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanEqualsInteger) mvInDim] c]] (delay acc)]
                                                                                                                          (delay
                                                                                                                            [(lam c1
                                                                                                                              [(lam c2
                                                                                                                                [(lam c3
                                                                                                                                  [(lam p0
                                                                                                                                    [(lam p1
                                                                                                                                      [(lam p2
                                                                                                                                        [(lam p3
                                                                                                                                          [(lam d4
                                                                                                                                            [[mvDot [[(builtin addInteger) c] (con integer 4)]] [[(builtin addInteger) acc] d4]])
                                                                                                                                          [[(builtin addInteger) [[(builtin addInteger) p0] p1]] [[(builtin addInteger) p2] p3]]])
                                                                                                                                        [[(builtin multiplyInteger) [[(builtin ffiLoadI8) wRow] c3]] [[(builtin ffiLoad32) mvX] c3]]])
                                                                                                                                      [[(builtin multiplyInteger) [[(builtin ffiLoadI8) wRow] c2]] [[(builtin ffiLoad32) mvX] c2]]])
                                                                                                                                    [[(builtin multiplyInteger) [[(builtin ffiLoadI8) wRow] c1]] [[(builtin ffiLoad32) mvX] c1]]])
                                                                                                                                  [[(builtin multiplyInteger) [[(builtin ffiLoadI8) wRow] c]] [[(builtin ffiLoad32) mvX] c]]])
                                                                                                                                [[(builtin addInteger) c] (con integer 3)]])
                                                                                                                              [[(builtin addInteger) c] (con integer 2)]])
                                                                                                                            [[(builtin addInteger) c] (con integer 1)]])]))))] (con integer 0)] (con integer 0)]])]))))] (con integer 0)] mvW]))))))))])
                                                                              (lam lnOut
                                                                                (lam lnIn
                                                                                  (lam lnW
                                                                                    (lam lnB
                                                                                      [(lam lnSum
                                                                                        [(lam lnMean
                                                                                          [(lam lnVarSum
                                                                                            [(lam lnStd
                                                                                              [[z
                                                                                                (lam ln3L
                                                                                                  (lam i
                                                                                                    (force [[[(force (builtin ifThenElse))
                                                                                                        [[(builtin lessThanEqualsInteger) (con integer 768)] i]] (delay (con unit ()))]
                                                                                                        (delay
                                                                                                          [(lam df
                                                                                                            [(lam norm
                                                                                                              [(lam y
                                                                                                                [(lam _lns
                                                                                                                  [ln3L [[(builtin addInteger) i] (con integer 1)]])
                                                                                                                [[[(builtin ffiStore32) lnOut] i] y]])
                                                                                                              [[(builtin addInteger)
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger) norm] [[(builtin ffiLoad32) lnW] i]]] (con integer 4096)]] [[(builtin ffiLoad32) lnB] i]]])
                                                                                                            [[(builtin quotientInteger) [[(builtin multiplyInteger) df] (con integer 4096)]] lnStd]])
                                                                                                          [[(builtin subtractInteger) [[(builtin ffiLoad32) lnIn] i]] lnMean]])])))] (con integer 0)])
                                                                                            [isqrt
                                                                                              [[(builtin addInteger)
                                                                                                [[(builtin quotientInteger) lnVarSum] (con integer 768)]] (con integer 168)]]])
                                                                                          [[[z
                                                                                            (lam ln2L
                                                                                              (lam i
                                                                                                (lam acc
                                                                                                  (force [[[(force (builtin ifThenElse))
                                                                                                      [[(builtin lessThanEqualsInteger) (con integer 768)] i]] (delay acc)]
                                                                                                      (delay
                                                                                                        [(lam df
                                                                                                          [[ln2L [[(builtin addInteger) i] (con integer 1)]]
                                                                                                            [[(builtin addInteger) acc] [[(builtin multiplyInteger) df] df]]])
                                                                                                        [[(builtin subtractInteger) [[(builtin ffiLoad32) lnIn] i]] lnMean]])]))))] (con integer 0)] (con integer 0)]])
                                                                                        [[(builtin quotientInteger) lnSum] (con integer 768)]])
                                                                                      [[[z
                                                                                        (lam ln1L
                                                                                          (lam i
                                                                                            (lam acc
                                                                                              (force [[[(force (builtin ifThenElse))
                                                                                                  [[(builtin lessThanEqualsInteger) (con integer 768)] i]] (delay acc)]
                                                                                                  (delay
                                                                                                    [[ln1L [[(builtin addInteger) i] (con integer 1)]]
                                                                                                      [[(builtin addInteger) acc] [[(builtin ffiLoad32) lnIn] i]]])]))))] (con integer 0)] (con integer 0)]]))))])
                                                                            (lam gv
                                                                              (force [[[(force (builtin ifThenElse))
                                                                                  [[(builtin lessThanEqualsInteger) gv] (con integer -16384)]] (delay (con integer 0))]
                                                                                  (delay
                                                                                    (force [[[(force (builtin ifThenElse))
                                                                                        [[(builtin lessThanEqualsInteger) (con integer 16384)] gv]] (delay gv)]
                                                                                        (delay
                                                                                          [(lam gx2
                                                                                            [(lam gx3
                                                                                              [(lam gin
                                                                                                [(lam gu
                                                                                                  [(lam gth
                                                                                                    [[(builtin quotientInteger)
                                                                                                      [[(builtin multiplyInteger) gv] [[(builtin addInteger) (con integer 4096)] gth]]] (con integer 8192)])
                                                                                                  (force [[[(force (builtin ifThenElse))
                                                                                                      [[(builtin lessThanEqualsInteger) gu] (con integer -12288)]] (delay (con integer -4096))]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse))
                                                                                                            [[(builtin lessThanEqualsInteger) (con integer 12288)] gu]] (delay (con integer 4096))]
                                                                                                            (delay
                                                                                                              [(lam gu2
                                                                                                                [(lam gtc
                                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) gtc] (con integer -4096)]] (delay (con integer -4096))]
                                                                                                                      (delay
                                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 4096)] gtc]] (delay (con integer 4096))] (delay gtc)]))]))
                                                                                                                [[(builtin quotientInteger)
                                                                                                                  [[(builtin multiplyInteger) gu] [[(builtin addInteger) (con integer 110592)] gu2]]]
                                                                                                                  [[(builtin addInteger) (con integer 110592)] [[(builtin multiplyInteger) (con integer 9)] gu2]]]])
                                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) gu] gu]] (con integer 4096)]])]))])])
                                                                                                [[(builtin quotientInteger) [[(builtin multiplyInteger) (con integer 3268)] gin]] (con integer 4096)]])
                                                                                              [[(builtin addInteger) gv]
                                                                                                [[(builtin quotientInteger) [[(builtin multiplyInteger) (con integer 183)] gx3]] (con integer 4096)]]])
                                                                                            [[(builtin quotientInteger) [[(builtin multiplyInteger) gx2] gv]] (con integer 4096)]])
                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) gv] gv]] (con integer 4096)]])]))]))])
                                                                          (lam ed
                                                                            (force [[[(force (builtin ifThenElse))
                                                                                [[(builtin lessThanEqualsInteger) ed] (con integer -45056)]] (delay (con integer 0))]
                                                                                (delay
                                                                                  [(lam ek
                                                                                    [(lam eraw
                                                                                      [(lam et3
                                                                                        [(lam et2
                                                                                          [(lam et1
                                                                                            [(lam et0
                                                                                              [(lam ediv
                                                                                                [[(builtin quotientInteger) et0] ediv])
                                                                                              [[[z
                                                                                                (lam p2L
                                                                                                  (lam pk
                                                                                                    (lam pa
                                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanEqualsInteger) pk] (con integer 0)]] (delay pa)]
                                                                                                          (delay
                                                                                                            [[p2L [[(builtin subtractInteger) pk] (con integer 1)]] [[(builtin multiplyInteger) pa] (con integer 2)]])]))))] ek] (con integer 1)]])
                                                                                            [[(builtin addInteger) (con integer 4096)]
                                                                                              [[(builtin quotientInteger) [[(builtin multiplyInteger) eraw] et1]] (con integer 4096)]]])
                                                                                          [[(builtin addInteger) (con integer 4096)]
                                                                                            [[(builtin quotientInteger) [[(builtin multiplyInteger) eraw] et2]] (con integer 8192)]]])
                                                                                        [[(builtin addInteger) (con integer 4096)]
                                                                                          [[(builtin quotientInteger) [[(builtin multiplyInteger) eraw] et3]] (con integer 12288)]]])
                                                                                      [[(builtin addInteger) (con integer 4096)] [[(builtin quotientInteger) eraw] (con integer 4)]]])
                                                                                    [[(builtin addInteger) ed] [[(builtin multiplyInteger) ek] (con integer 2839)]]])
                                                                                  [[(builtin quotientInteger) [[(builtin subtractInteger) (con integer 0)] ed]] (con integer 2839)]])]))])
                                                                        (lam qn
                                                                          (force [[[(force (builtin ifThenElse)) [[(builtin lessThanEqualsInteger) qn] (con integer 0)]] (delay (con integer 0))]
                                                                              (delay
                                                                                [(lam g0
                                                                                  [[[z
                                                                                    (lam sqL
                                                                                      (lam sx
                                                                                        (lam sprev
                                                                                          [(lam nx
                                                                                            (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) nx] sx]] (delay nx)]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) nx] sprev]]
                                                                                                      (delay
                                                                                                        (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) nx] sx]] (delay nx)] (delay sx)]))] (delay [[sqL nx] sx])]))]))
                                                                                          [[(builtin quotientInteger)
                                                                                            [[(builtin addInteger) sx] [[(builtin quotientInteger) qn] sx]]] (con integer 2)]])))] g0] (con integer -1)])
                                                                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) qn] (con integer 16384)]] (delay (con integer 128))]
                                                                                    (delay
                                                                                      (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) qn] (con integer 262144)]] (delay (con integer 512))]
                                                                                          (delay
                                                                                            (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) qn] (con integer 4194304)]] (delay (con integer 2048))]
                                                                                                (delay
                                                                                                  (force [[[(force (builtin ifThenElse))
                                                                                                      [[(builtin lessThanInteger) qn] (con integer 67108864)]] (delay (con integer 8192))] (delay (con integer 32768))]))]))]))])])]))])
                                                                      [(builtin ffiAlloc) (con integer 1024)]])
                                                                    [(builtin ffiAlloc) (con integer 512)]])
                                                                  [(builtin ffiAlloc) (con integer 9437184)]])
                                                                [(builtin ffiAlloc) (con integer 9437184)]])
                                                              [(builtin ffiAlloc) (con integer 1024)]])
                                                            [(builtin ffiAlloc) (con integer 12288)]])
                                                          [(builtin ffiAlloc) (con integer 3072)]])
                                                        [(builtin ffiAlloc) (con integer 9216)]])
                                                      [(builtin ffiAlloc) (con integer 3072)]])
                                                    [(builtin ffiAlloc) (con integer 3072)]])
                                                  [[(builtin ffiLoad32) hdrPtr] (con integer 9)]])
                                                [[(builtin addInteger) hdrPtr] [[(builtin ffiLoad32) hdrPtr] (con integer 8)]]])
                                              [[(builtin addInteger) hdrPtr] [[(builtin ffiLoad32) hdrPtr] (con integer 7)]]])
                                            [[(builtin addInteger) hdrPtr] [[(builtin ffiLoad32) hdrPtr] (con integer 6)]]])
                                          [[(builtin addInteger) hdrPtr] [[(builtin ffiLoad32) hdrPtr] (con integer 5)]]])
                                        [[(builtin addInteger) hdrPtr] [[(builtin ffiLoad32) hdrPtr] (con integer 4)]]])
                                      [[(builtin addInteger) hdrPtr] [[(builtin ffiLoad32) hdrPtr] (con integer 3)]]])
                                    [[(builtin addInteger) hdrPtr] [[(builtin ffiLoad32) hdrPtr] (con integer 2)]]])
                                  [[(builtin addInteger) hdrPtr] [[(builtin ffiLoad32) hdrPtr] (con integer 1)]]])
                                [[(builtin addInteger) hdrPtr] [[(builtin ffiLoad32) hdrPtr] (con integer 0)]]])
                              [(lam evp
                                (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) evp] (con integer 0)]] (delay (con integer 32))]
                                    (delay
                                      [(lam pval
                                        [(lam pmcl
                                          (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) pmcl] (con integer 1)]] (delay (con integer 1))]
                                              (delay
                                                (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) (con integer 200)] pmcl]] (delay (con integer 200))] (delay pmcl)]))]))
                                        pval])
                                      [[[z
                                        (lam pmL
                                          (lam pi
                                            (lam pacc
                                              [(lam pch
                                                (force [[[(force (builtin ifThenElse))
                                                    (force [[[(force (builtin ifThenElse)) [[(builtin lessThanInteger) pch] (con integer 48)]] (delay (con bool True))]
                                                        (delay [[(builtin lessThanInteger) (con integer 57)] pch])])]
                                                    (delay
                                                      (force [[[(force (builtin ifThenElse)) [[(builtin equalsInteger) pi] (con integer 0)]] (delay (con integer 32))] (delay pacc)]))]
                                                    (delay
                                                      [[pmL [[(builtin addInteger) pi] (con integer 1)]]
                                                        [[(builtin addInteger) [[(builtin multiplyInteger) pacc] (con integer 10)]] [[(builtin subtractInteger) pch] (con integer 48)]]])]))
                                              [[(builtin ffiLoadI8) evp] pi]])))] (con integer 0)] (con integer 0)]])]))
                              [(builtin unIData)
                                [[[(builtin ffiCall) cGetenv] (con string "s->p")]
                                  [[(force (builtin mkCons))
                                    [(builtin bData) (con bytestring #475054325f4d41585f544f4b454e53)]] (con (list data) [])]]]]])]))
                      [(lam fp
                        (force [[[(force (builtin ifThenElse))
                            [[(builtin equalsInteger) [(builtin unIData) fp]] (con integer 0)]]
                            (delay
                              [(lam _err
                                (con integer 0))
                              [[[(builtin ffiCall) cWrite] (con string "ipl->l")]
                                [[(force (builtin mkCons)) [(builtin iData) (con integer 2)]]
                                  [[(force (builtin mkCons))
                                    [(builtin bData)
                                      (con bytestring #677074322e75706c633a206661696c656420746f206f70656e20677074325f71382e62696e202872756e20707265706172655f677074322e7079206669727374290a)]]
                                    [[(force (builtin mkCons)) [(builtin iData) (con integer 66)]] (con (list data) [])]]]]])]
                            (delay
                              [(lam _skEnd
                                [(lam fsz
                                  [(lam _skSet
                                    [(lam fbuf
                                      [(lam _rd
                                        [(lam _cl
                                          fbuf)
                                        [[[(builtin ffiCall) cFclose] (con string "p->i")] [[(force (builtin mkCons)) fp] (con (list data) [])]]])
                                      [[[(builtin ffiCall) cFread] (con string "pllp->l")]
                                        [[(force (builtin mkCons)) [(builtin iData) fbuf]]
                                          [[(force (builtin mkCons)) [(builtin iData) (con integer 1)]]
                                            [[(force (builtin mkCons)) [(builtin iData) fsz]] [[(force (builtin mkCons)) fp] (con (list data) [])]]]]]])
                                    [(builtin ffiAlloc) fsz]])
                                  [[[(builtin ffiCall) cFseek] (con string "pli->i")]
                                    [[(force (builtin mkCons)) fp]
                                      [[(force (builtin mkCons)) [(builtin iData) (con integer 0)]]
                                        [[(force (builtin mkCons)) [(builtin iData) (con integer 0)]] (con (list data) [])]]]]])
                                [(builtin unIData)
                                  [[[(builtin ffiCall) cFtell] (con string "p->l")] [[(force (builtin mkCons)) fp] (con (list data) [])]]]])
                              [[[(builtin ffiCall) cFseek] (con string "pli->i")]
                                [[(force (builtin mkCons)) fp]
                                  [[(force (builtin mkCons)) [(builtin iData) (con integer 0)]]
                                    [[(force (builtin mkCons)) [(builtin iData) (con integer 2)]] (con (list data) [])]]]]])]))
                      [[[(builtin ffiCall) cFopen] (con string "ss->p")]
                        [[(force (builtin mkCons))
                          [(builtin bData) (con bytestring #677074325f71382e62696e)]]
                          [[(force (builtin mkCons)) [(builtin bData) (con bytestring #7262)]] (con (list data) [])]]]]])
                    [[(builtin ffiSym) libc] (con string "getenv")]])
                  [[(builtin ffiSym) libc] (con string "read")]])
                [[(builtin ffiSym) libc] (con string "write")]])
              [[(builtin ffiSym) libc] (con string "fclose")]])
            [[(builtin ffiSym) libc] (con string "fread")]])
          [[(builtin ffiSym) libc] (con string "ftell")]])
        [[(builtin ffiSym) libc] (con string "fseek")]])
      [[(builtin ffiSym) libc] (con string "fopen")]])
    [(builtin ffiOpen) (con string "")]])
  (lam f [(lam x [f (lam v [[x x] v])]) (lam x [f (lam v [[x x] v])])])]
)
