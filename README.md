# ORIGIN: Constructive Computation as an Alternative Foundation for Artificial Intelligence

## Abstract

Contemporary artificial intelligence is largely built upon neural computation. Deep neural networks have demonstrated considerable success across language processing, perception, classification, generation, and other computational tasks. Their capabilities, however, are closely associated with a particular method of computation: learning through the optimization of numerical parameters across interconnected layers.

This work investigates an alternative approach. ORIGIN is an experimental architecture designed around the construction, composition, and verification of executable computational structures. Rather than transferring knowledge through neural representations or encoding learned behavior in large collections of optimized weights, ORIGIN aims to acquire capabilities by constructing mechanisms that perform identifiable operations.

The architecture is organized around **Constructive Operation Units (COUs)**, small computational mechanisms that can be evaluated independently and composed into larger procedures. **Recursive Structural Acquisition (RSA)** describes the proposed process through which ORIGIN identifies structure in incoming information, constructs corresponding mechanisms, tests their behavior, and incorporates successful results into its existing computational system.

The central hypothesis is that certain forms of machine intelligence can be developed through the acquisition and organization of computational procedures rather than neural parameter optimization. This paper defines the architectural principles, proposed components, construction methodology, and limitations of ORIGIN. It does not claim that the architecture has demonstrated general intelligence or superiority over neural networks. Its immediate objective is to establish whether a non-neural system can construct, retain, and reuse increasingly capable computational structures.

---

## 1. Introduction

The development of artificial intelligence has been strongly influenced by neural networks. Their ability to learn complex relationships from data has made them effective across an increasingly broad range of applications. The Transformer architecture, for example, demonstrated that attention-based computation could provide an effective alternative to recurrent sequence processing, establishing a foundation for many subsequent language models.

More recent research has investigated whether existing neural architectures can be transformed into different neural architectures without losing the capabilities they have acquired. *Network of Theseus (NoT)* is one example: it progressively replaces components of a guide network with components from a target architecture, using representational similarity to preserve useful computation during the transition.

These developments demonstrate that the internal organization of an artificial intelligence system is not necessarily fixed. They also raise a broader question: **must the underlying computational structure remain neural in the first place?**

ORIGIN approaches this question from a different direction. Instead of optimizing an existing network or transferring its representations into another network, ORIGIN investigates whether useful computational capabilities can be constructed directly. Its fundamental objects are not neurons, learned weights, or latent representations—they are executable mechanisms with defined operations, inputs, outputs, and conditions under which their results are considered valid.

The research is guided by three questions:
1. Can a computational system construct useful procedures from structured observations rather than relying on neural parameter optimization?
2. Can independently constructed procedures be composed into increasingly capable systems while preserving verifiability?
3. Can the resulting system generalize beyond the specific procedures and examples from which its capabilities were initially acquired?

---

## 2. Computational Foundations

### 2.1 Neural computation and architectural transfer

```
Neural training:        D -> theta
Architecture transfer:  G -> T
ORIGIN:                 I -> C -> P
```

Here `D` represents training data, `theta` represents learned neural parameters, `G` represents a guide architecture, `T` represents a target architecture, `I` represents incoming information, `C` represents constructed mechanisms, and `P` represents composed procedures.

### 2.2 Constructive computation

ORIGIN treats computation as something the system should be able to organize and construct. A procedure is not considered useful merely because it produces an output; its operations, requirements, intermediate results, and validity conditions must be sufficiently defined to permit evaluation.

---

## 3. Architectural Overview

ORIGIN is organized into seven cooperating subsystems:

1. **Experience Interface:** Entry point for language, observations, measurements, and structured data.
2. **Structural Interpreter:** Identifies entities, operations, properties, and conditions without acting as a hidden neural language model.
3. **Constructive Core:** Creates, composes, and revises Constructive Operation Units (COUs).
4. **Causal Engine:** Represents and examines causal relationships between events and operations.
5. **Cognitive Memory:** Preserves verified mechanisms, composed procedures, and evaluation records.
6. **Discovery Engine:** Investigates problems where existing mechanisms are insufficient by generating candidate constructions.
7. **Verification and Evolution:** Evaluates constructed mechanisms for correctness, cost, bounds, and compliance before retention.

---

## 4. The ORIGIN Ecosystem

ORIGIN is a **family of computational systems**, not just one program. Its central intelligence is the foundation; its specialized subtypes extend that intelligence into specific domains.

> **ORIGIN is the brain. VISCERA is one of the systems that brain can develop and operate.**

| System | Status | Responsibility |
| :--- | :--- | :--- |
| **ORIGIN** | Core intelligence | General intelligence, RSA, COU construction/composition, causal reasoning, memory, verification |
| **VISCERA** | Active / in development | Visual Intelligence through Structural Composition, Evaluation, Reconstruction and Acquisition (CVR, RVA, IGR, PRA, MSE) |
| **VISCERA Video** | Future extension | Temporal visual construction, frame-to-frame identity preservation, motion interpolation |
| *Chatbot prototype* | Scrapped | Early conversational experiment (retired in favor of core ORIGIN & VISCERA) |

### Key Ecosystem Principles
- **ORIGIN is the foundation.** Its purpose is to investigate and develop a non-neural computational foundation for intelligence.
- **Its capabilities are extensible.** Image generation, video generation, programming, mathematics, research, and language are possible application domains.
- **Specialized systems have their own architectures.** VISCERA is a dedicated visual system that can use ORIGIN's reasoning, acquisition, memory, and verification capabilities without becoming ORIGIN's brain.
- **Planned vs. demonstrated:** These are active and planned research directions, not capabilities already demonstrated at general intelligence scale.

---

## 5. Constructive Operation Units (COUs) & Recursive Structural Acquisition (RSA)

A **COU** is defined as `C = (I, O, F, V, E)` (input spec, output spec, executable operation, validity conditions, evaluation requirements). Compatible units compose as `P = C_n o ... o C_1`.

**RSA** develops capabilities through the cycle:
`I_t -> S_t -> C_t -> P_t -> E_t -> M_{t+1}`
(structural acquisition → mechanism construction → composition → evaluation → retention → recursive application).

---

## 6. Feasibility, Limitations & Status

ORIGIN is an experimental research project. Automatic procedure discovery and cross-domain abstraction remain open research problems. No result should be described as generalization without specifying tested conditions, reproducible measurements, and the limits of the evidence.
